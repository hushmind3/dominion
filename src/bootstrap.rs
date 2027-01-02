//! Runtime composition. The process claims its port before touching durable
//! state, so opening an already-running app cannot interrupt its approvals.
use crate::{
    api, config::Config, db::Store, engine, migrations, platform, plugin_host, state::AppState, vault::Vault,
};
use std::future::IntoFuture;

pub async fn run(args: Vec<String>) -> Result<(), String> {
    if args.first().map(String::as_str) == Some("relay") {
        let mut host = std::env::var("DOMINION_RELAY_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
        let mut port: u16 = std::env::var("DOMINION_RELAY_PORT")
            .ok()
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or(8787);
        let mut index = 1;
        while index < args.len() {
            match args[index].as_str() {
                "--port" => {
                    port = args
                        .get(index + 1)
                        .and_then(|value| value.parse().ok())
                        .ok_or("relay --port requires a port number")?;
                    index += 2;
                }
                "--host" => {
                    host = args
                        .get(index + 1)
                        .cloned()
                        .ok_or("relay --host requires an address")?;
                    index += 2;
                }
                other => return Err(format!("unknown relay option: {other}")),
            }
        }
        return crate::api::relay::run_relay(&host, port).await;
    }
    if platform::handle_control(&args)? {
        return Ok(());
    }
    let open_browser = platform::prepare_launch(&args);
    serve(
        Config::from_env(),
        open_browser,
        std::env::var_os("DOMINION_DESKTOP_PARENT").is_some(),
    )
    .await
}
async fn serve(mut config: Config, open_browser: bool, parent_bound: bool) -> Result<(), String> {
    let bind_host = std::env::var("DOMINION_BIND")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "0.0.0.0".to_string());
    let listener = match tokio::net::TcpListener::bind((bind_host.as_str(), config.port)).await {
        Ok(listener) => listener,
        Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
            println!("DOMINION already running on port {}", config.port);
            if open_browser {
                platform::open_url(config.port);
            }
            return Ok(());
        }
        Err(error) => return Err(format!("cannot bind {bind_host}:{}: {error}", config.port)),
    };
    config.port = listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    std::fs::create_dir_all(&config.data_dir).map_err(|error| {
        format!(
            "cannot create data directory {}: {error}",
            config.data_dir.display()
        )
    })?;
    // Finish an interrupted restore before either SQLite or the vault is
    // opened. Never run migrations against a half-restored DB/key pair.
    if crate::engine::restore_transaction::recover_before_open(
        &config.db_path(),&config.key_path()
    )? {
        eprintln!("DOMINION recovered a previously interrupted database/key restore");
    }
    let store = Store::open(&config.db_path()).map_err(|error| {
        format!(
            "cannot open database {}: {error}",
            config.db_path().display()
        )
    })?;
    let vault = Vault::open(&config.key_path());
    let state = AppState::new(config.clone(), store, vault);
    migrations::run(&state)?;
    // OAuth polls live in memory; a restart cannot complete an in-flight
    // login, so do not leave a stale device code visible in the UI.
    if let Some(mut login) = state.store.get(crate::kinds::auth::CODEX_LOGIN, "codex") {
        if matches!(
            login["status"].as_str(),
            Some("pending" | "device_pending")
        ) {
            login["status"] = serde_json::json!("error");
            login["message"] = serde_json::json!(
                "서버가 재시작되어 로그인을 다시 시작해야 합니다."
            );
            state.store.put(crate::kinds::auth::CODEX_LOGIN, &login);
        }
    }
    crate::addons::continuity::flush(&state,None);
    engine::jobs::recover(&state);
    api::sdk::recover(&state);
    engine::wake::recover(&state);
    engine::improve::recover_finalizations(&state);
    engine::algorithms::seed(&state);
    if let Err(error)=crate::addons::skill_authoring::install_builtins(&state) {
        eprintln!("기본 스킬 설치 실패 (기존 스킬 유지): {error}");
    }
    // Account-scoped cloud sync and the local model relay run beside the
    // engine; both are inactive until the user signs in to DOMINION Cloud.
    api::cloud_link::start(state.clone());
    // Self-hosted relay client: polls the configured relay for paired phone
    // traffic. Inactive until the owner enables a relay in settings.
    api::relay::start_client(state.clone(), config.port);
    // Cloud-free PC-to-PC discovery, linking and snapshot sync on the local
    // network. Inactive until the user links another PC on this Wi-Fi.
    api::peer_sync::start(state.clone());
    engine::jobs::start(state.clone());
    engine::assistant::start_scheduler(state.clone());
    engine::maintenance::start(state.clone());
    // The outer autonomy loop: keeps every open goal working round after
    // round. Started after the job dispatcher so enqueued continuations are
    // immediately claimable.
    engine::goal_loop::start(state.clone());
    // Messaging is an optional extension supervisor, never a core service.
    engine::extensions::channels::start_inbound(state.clone());
    // Admin listener (pairing approval, device list/revoke, manual token
    // issuance) is a separate loopback-only listener. It is never mounted on
    // the public engine router proxied by Tailscale Serve.
    let preferred_admin_port: u16 = std::env::var("DOMINION_ADMIN_PORT")
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(4318);
    let mut admin_bound: Option<u16> = None;
    let mut last_admin_error = String::new();
    for offset in 0..16u16 {
        let candidate = preferred_admin_port.saturating_add(offset);
        match tokio::net::TcpListener::bind(("127.0.0.1", candidate)).await {
            Ok(admin_listener) => {
                let bound = admin_listener
                    .local_addr()
                    .map(|address| address.port())
                    .unwrap_or(candidate);
                let admin_app = api::engine_pair::admin_router(state.clone(), bound);
                tokio::spawn(async move {
                    if let Err(error) = axum::serve(admin_listener, admin_app).await {
                        eprintln!("DOMINION admin listener error: {error}");
                    }
                });
                state.admin_port.store(bound, std::sync::atomic::Ordering::SeqCst);
                admin_bound = Some(bound);
                break;
            }
            Err(error) => last_admin_error = error.to_string(),
        }
    }
    if admin_bound.is_none() {
        eprintln!("DOMINION admin listener unavailable starting at 127.0.0.1:{preferred_admin_port}: {last_admin_error}");
    }
    let app = api::router(state.clone())
        .into_make_service_with_connect_info::<std::net::SocketAddr>();
    // Keep the engine's own "listening on" line first: launchers and tests
    // discover the public engine origin from the first match.
    println!(
        "DOMINION (rust engine) listening on http://127.0.0.1:{}",
        config.port
    );
    if let Some(bound) = admin_bound {
        println!("DOMINION admin (loopback only) listening on http://127.0.0.1:{bound}");
    }
    println!("  data      : {}", config.data_dir.display());
    println!("  web       : {}", config.web_dir.display());
    println!("  workspace : {}", config.workspace.display());
    if open_browser {
        platform::open_url(config.port);
    }
    let result = if parent_bound {
        serve_until_parent_disconnect(listener, app, tokio::io::stdin()).await
    } else {
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await
            .map_err(|error| format!("server error: {error}"))
    };
    api::extension_process::stop_all(&state).await;
    let _ = plugin_host::stop(&state).await;
    api::discovery::shutdown();
    result
}
async fn serve_until_parent_disconnect(
    input_listener: tokio::net::TcpListener,
    app: axum::extract::connect_info::IntoMakeServiceWithConnectInfo<
        axum::Router,
        std::net::SocketAddr,
    >,
    mut parent: impl tokio::io::AsyncRead + Unpin,
) -> Result<(), String> {
    use tokio::io::AsyncReadExt;
    let parent_closed = async {
        let mut bytes = [0u8; 64];
        loop {
            match parent.read(&mut bytes).await {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
        }
    };
    // SSE clients can stay open during the native host's Exit callback. Drop
    // serving immediately on EOF; returning from main drops worker/tool guards.
    tokio::select! {
        result=axum::serve(input_listener,app).into_future()=>result.map_err(|error|format!("server error: {error}")),
        _=parent_closed=>Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[tokio::test]
    async fn duplicate_start_does_not_modify_the_running_engines_database() {
        let listener = tokio::net::TcpListener::bind(("0.0.0.0", 0))
            .await
            .unwrap();
        let root =
            std::env::temp_dir().join(format!("dominion-duplicate-start-{}", uuid::Uuid::new_v4()));
        let config = Config {
            port: listener.local_addr().unwrap().port(),
            data_dir: root.clone(),
            web_dir: root.join("web"),
            workspace: root.clone(),
        };
        let store = Store::open(&config.db_path()).unwrap();
        store.put(crate::kinds::approval::APPROVAL, &json!({"id":"live","status":"pending"}));
        store.put(crate::kinds::provider::PROVIDER, &json!({"id":"live","apiKey":"do-not-touch"}));
        serve(config, false, false).await.unwrap();
        assert_eq!(store.get(crate::kinds::approval::APPROVAL, "live").unwrap()["status"], "pending");
        assert_eq!(
            store.get(crate::kinds::provider::PROVIDER, "live").unwrap()["apiKey"],
            "do-not-touch"
        );
        assert!(!root.join("secret.key").exists());
        drop(store);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[tokio::test]
    async fn native_parent_eof_drops_server_even_with_a_live_sse_client() {
        use axum::{
            response::sse::{Event, Sse},
            routing::get,
        };
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        let app=axum::Router::new().route("/events",get(||async {Sse::new(async_stream::stream! {yield Ok::<_,std::convert::Infallible>(Event::default().data("ready"));std::future::pending::<()>().await;})}));
        let (writer, reader) = tokio::io::duplex(64);
        let server = tokio::spawn(serve_until_parent_disconnect(
            listener,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            reader,
        ));
        let response = reqwest::Client::new()
            .get(format!("http://127.0.0.1:{port}/events"))
            .send()
            .await
            .unwrap();
        assert!(response.status().is_success());
        drop(writer);
        tokio::time::timeout(std::time::Duration::from_secs(1), server)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        drop(response);
    }
}
