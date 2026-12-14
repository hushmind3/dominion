//! Owner-boundary middleware: loopback Host authority, cross-origin
//! write rejection, owner-token gates for sensitive/escalating writes,
//! and same-origin-or-token owner-action endpoints.
use super::sdk_plugins;
use crate::state::AppState;
use axum::{
    extract::{Request, State},
    http::{header, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

/// Worker-only ingress has its own mandatory per-device or legacy secret.
/// It must not require the separate owner admin credential.
pub(super) fn worker_ingress(path:&str)->bool{
    path=="/api/remote/claim"||(path.starts_with("/api/remote/jobs/")
        &&(path.ends_with("/heartbeat")||path.ends_with("/finish")
            ||path.ends_with("/artifact/upload")))
}
/// Browser DNS rebinding and forwarded Host spoofing must not make owner
/// GET endpoints readable. The listener binds loopback; remote Worker ingress
/// has its own credential, while remote owner control always needs admin auth.
fn is_local_owner_host(host: &str, port: u16) -> bool {
    let normalized=host.to_ascii_lowercase();
    normalized==format!("localhost:{port}")
        || normalized==format!("127.0.0.1:{port}")
}
pub(super) async fn guard_owner_host(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let path=request.uri().path();
    // Remote coordinator endpoints are handled by their dedicated admin token
    // guard; device ingress is authenticated by per-device credentials.
    if path.starts_with("/api/remote/") {
        return next.run(request).await;
    }
    let host=request.headers().get(header::HOST)
        .and_then(|value|value.to_str().ok());
    let local=host.is_some_and(|host|is_local_owner_host(host,state.config.port));
    // In-process Router::oneshot unit tests omit the Host header entirely.
    // Network binaries are compiled without cfg(test) and reject that case.
    let internal_test_request=cfg!(test) && host.is_none();
    if local || internal_test_request {
        return next.run(request).await;
    }
    // Explicitly authenticated reverse-proxied owner control is permitted.
    // Merely choosing a different Host or supplying an Origin cannot grant it.
    let configured=std::env::var("DOMINION_ADMIN_TOKEN").unwrap_or_default();
    let presented=request.headers().get("x-dominion-token")
        .and_then(|value|value.to_str().ok()).unwrap_or("");
    if !configured.trim().is_empty()
        && crate::identity::tokens_equal(configured.trim(), presented) {
        return next.run(request).await;
    }
    (StatusCode::FORBIDDEN,
        Json(json!({"error":"untrusted Host for local owner API"}))
    ).into_response()
}

/// Rejects cross-origin writes so a random website cannot drive the local
/// computer-control API. Owner-controlled distributed endpoints require an
/// explicit admin secret whenever exposed, regardless of the local default.
pub(super) async fn guard_writes(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let is_worker=worker_ingress(request.uri().path());
    let is_plugin=sdk_plugins::ingress(request.method(),request.uri().path());
    let is_remote_owner=request.uri().path().starts_with("/api/remote/")&&!is_worker;
    let configured=std::env::var("DOMINION_ADMIN_TOKEN").unwrap_or_default();
    if is_remote_owner{
        if configured.trim().is_empty(){
            return (StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error":"Remote coordinator requires DOMINION_ADMIN_TOKEN"}))
            ).into_response();
        }
        let presented=request.headers().get("x-dominion-token")
            .and_then(|v|v.to_str().ok()).unwrap_or("");
        if !crate::identity::tokens_equal(configured.trim(), presented){
            return (StatusCode::UNAUTHORIZED,
                Json(json!({"error":"remote owner admin token required"}))).into_response();
        }
    }
    let method = request.method().clone();
    if !matches!(method, Method::GET | Method::HEAD | Method::OPTIONS) {
        let port = state.config.port;
        if let Some(origin) = request
            .headers()
            .get(header::ORIGIN)
            .and_then(|value| value.to_str().ok())
        {
            let allowed = origin == format!("http://127.0.0.1:{port}")
                || origin == format!("http://localhost:{port}");
            if !allowed {
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({ "error": "cross-origin write blocked" })),
                )
                    .into_response();
            }
        }
        if !is_worker&&!is_plugin&&!configured.trim().is_empty(){
                let token=configured;
                let provided = request
                    .headers()
                    .get("x-dominion-token")
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or("");
                if !crate::identity::tokens_equal(token.trim(), provided) {
                    return (
                        StatusCode::UNAUTHORIZED,
                        Json(json!({ "error": "admin token required" })),
                    )
                        .into_response();
                }
        }
    }
    // Sensitive writes require the owner token even on loopback: policy
    // escalation, backup restore and key rotation are exactly what a
    // stray local process would use to take over the agent. Ordinary
    // policy saves (tightening, mode to plan/default) stay friction-free.
    let path = request.uri().path().to_string();
    let always_sensitive = matches!(path.as_str(),
        "/api/system/restore"
        | "/api/system/backup-keys/rotate"
        | "/api/system/secret-key/rotate");
    if method == Method::POST && (always_sensitive || path == "/api/policy") {
        let presented = request.headers().get("x-dominion-token")
            .and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let authorized = crate::identity::tokens_equal(&state.owner_token, &presented);
        if always_sensitive && !authorized {
            return (StatusCode::UNAUTHORIZED, Json(json!({
                "error": "민감한 작업에는 소유자 토큰이 필요합니다. 설정의 관리자 토큰에 데이터 폴더의 owner.token 값을 입력하세요."
            }))).into_response();
        }
        if path == "/api/policy" && !authorized {
            let (parts, body) = request.into_parts();
            let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
                Ok(bytes) => bytes,
                Err(_) => return (StatusCode::BAD_REQUEST,
                    Json(json!({"error": "정책 본문을 읽을 수 없습니다."}))).into_response(),
            };
            let parsed: serde_json::Value =
                serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
            if policy_escalates(&parsed) {
                return (StatusCode::UNAUTHORIZED, Json(json!({
                    "error": "권한을 넓히는 변경에는 소유자 토큰이 필요합니다. 설정의 관리자 토큰에 데이터 폴더의 owner.token 값을 입력하세요."
                }))).into_response();
            }
            let request = Request::from_parts(parts, axum::body::Body::from(bytes));
            return next.run(request).await;
        }
    }
    // Owner-action endpoints: approving work, deciding quarantine,
    // promoting learned skills, installing market code. A stray local
    // process (MCP child, plugin host, approved shell) must not pose as
    // the owner: require the owner token or a same-origin browser
    // Origin. Forging Origin is still possible for a local process, so
    // this raises the bar rather than closing it; the residual is
    // documented in the permission audit.
    let owner_action = method == Method::POST && matches!(path.as_str(),
        "/api/approvals"
        | "/api/mcp/quarantine/decide"
        | "/api/memory/learning/review"
        | "/api/memory/learning/rollback"
        | "/api/market/install")
        || (method == Method::POST && path.starts_with("/api/memory/patterns/"))
        // Generic collection writes (memory/skill/mcp/knowledge) are
        // owner surfaces; agents write through gated tools, not HTTP.
        || (matches!(method, Method::POST | Method::DELETE)
            && ["/api/memories", "/api/skills", "/api/mcp", "/api/knowledge"]
                .iter().any(|prefix| path == *prefix
                    || path.starts_with(&format!("{prefix}/"))));
    if owner_action {
        let presented = request.headers().get("x-dominion-token")
            .and_then(|v| v.to_str().ok()).unwrap_or("");
        let authorized = crate::identity::tokens_equal(&state.owner_token, presented);
        let port = state.config.port;
        let same_origin = request.headers().get(header::ORIGIN)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|origin| {
                origin == format!("http://127.0.0.1:{port}")
                    || origin == format!("http://localhost:{port}")
            });
        if !authorized && !same_origin {
            return (StatusCode::UNAUTHORIZED, Json(json!({
                "error": "소유자 행위에는 같은 화면에서 온 요청이나 소유자 토큰이 필요합니다."
            }))).into_response();
        }
    }
    // Session/job creation carrying a widened delegation scope is a
    // policy escalation by another door; same owner-token rule as
    // POST /api/policy.
    if method == Method::POST && matches!(path.as_str(), "/api/sessions" | "/api/jobs") {
        let presented = request.headers().get("x-dominion-token")
            .and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        if !crate::identity::tokens_equal(&state.owner_token, &presented) {
            let (parts, body) = request.into_parts();
            let bytes = match axum::body::to_bytes(body, 1024 * 1024).await {
                Ok(bytes) => bytes,
                Err(_) => return (StatusCode::BAD_REQUEST,
                    Json(json!({"error": "요청 본문을 읽을 수 없습니다."}))).into_response(),
            };
            let parsed: serde_json::Value =
                serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
            if policy_escalates(&parsed) {
                return (StatusCode::UNAUTHORIZED, Json(json!({
                    "error": "권한을 넓히는 세션·작업 생성에는 소유자 토큰이 필요합니다."
                }))).into_response();
            }
            let request = Request::from_parts(parts, axum::body::Body::from(bytes));
            return next.run(request).await;
        }
    }
    next.run(request).await
}

/// A policy save that widens what the agent may do without asking.
fn policy_escalates(body: &serde_json::Value) -> bool {
    body["autoApproveAll"].as_bool() == Some(true)
        || body["autoApproveMcp"].as_bool() == Some(true)
        || matches!(body["permissionMode"].as_str(), Some("auto" | "full"))
        || matches!(body["autonomyLevel"].as_str(), Some("maximum" | "full"))
        || body["autoApprove"].as_array().is_some_and(|list| !list.is_empty())
        || body["permissionRules"].as_array().is_some_and(|rules| {
            rules.iter().any(|rule| rule["effect"].as_str() == Some("allow"))
        })
}

#[cfg(test)]
mod remote_worker_route_tests{
    use super::*;
    #[test]
    fn policy_escalation_detection_covers_widening_only(){
        for widening in [
            json!({"autoApproveAll": true}),
            json!({"permissionMode": "full"}),
            json!({"autonomyLevel": "maximum"}),
            json!({"autoApproveMcp": true}),
            json!({"permissionRules": [{"effect": "allow", "tool": "shell_exec"}]}),
        ] {
            assert!(policy_escalates(&widening), "{widening}");
        }
        for tightening in [
            json!({"autoApproveAll": false}),
            json!({"permissionMode": "plan"}),
            json!({"permissionMode": "default"}),
            json!({"permissionRules": [{"effect": "deny", "tool": "shell_exec"}]}),
            json!({"killSwitch": true}),
        ] {
            assert!(!policy_escalates(&tightening), "{tightening}");
        }
    }
    #[test]
    fn only_loopback_host_and_exact_listener_port_are_local_owner_authority(){
        assert!(is_local_owner_host("127.0.0.1:4317",4317));
        assert!(is_local_owner_host("LOCALHOST:4317",4317));
        for rejected in ["evil.example:4317","localhost.evil:4317",
            "127.0.0.1:9999","localhost:4318","127.0.0.1",
            "[::1]:4317","127.0.0.1:4317.evil"] {
            assert!(!is_local_owner_host(rejected,4317),"{rejected}");
        }
    }
    #[test]
    fn remote_machine_write_paths_never_bypass_owner_admin_policy(){
        assert!(worker_ingress("/api/remote/claim"));
        assert!(worker_ingress("/api/remote/jobs/remote:123/heartbeat"));
        assert!(worker_ingress("/api/remote/jobs/remote:123/finish"));
        assert!(worker_ingress("/api/remote/jobs/remote:123/artifact/upload"));
        assert!(!worker_ingress("/api/remote/jobs/remote:123/artifact/review"));
        for path in ["/api/remote/workers","/api/remote/workers/a/rotate",
            "/api/remote/workers/a/state","/api/remote/jobs","/api/remote/reconcile",
            "/api/remote/jobs/a/review","/api/remote/jobs/a/cancel"]{
            assert!(!worker_ingress(path),"{path}");
        }
    }
}
