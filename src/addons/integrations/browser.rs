//! Browser GUI control through the Chrome DevTools Protocol.
//!
//! DOMINION launches a local Chrome/Chromium instance with remote debugging
//! enabled and drives it over CDP. Every call opens a short-lived websocket to
//! the current page target, sends one command and closes it, so the engine
//! never holds a socket open between tool calls.

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

struct Session {
    /// `None` means the session is attached to an externally launched browser
    /// (e.g. the user's own Chrome with a debug port). We never kill it.
    child: Option<Child>,
    port: u16,
    profile: PathBuf,
    /// True when DOMINION launched this profile itself. Managed profiles get
    /// their DevToolsActivePort file cleaned up on close; the user's own
    /// profile is never modified that way.
    managed: bool,
    /// CDP tab IDs are owned by the initiating agent/session. Never select
    /// the first arbitrary tab: another agent may be operating there.
    owned_tabs: HashMap<String,String>,
}

static SESSION: OnceLock<Mutex<Option<Session>>> = OnceLock::new();
/// Serializes Chrome startup, tab ownership and actions so concurrent agents
/// cannot interleave two operations against the same UI snapshot.
static BROWSER_ACTION_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn session() -> &'static Mutex<Option<Session>> {
    SESSION.get_or_init(|| Mutex::new(None))
}

fn chrome_bin() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("DOMINION_CHROME") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    let mac_apps: [&str; 4] = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    ];
    if cfg!(target_os = "macos") {
        if let Some(path) = mac_apps.iter().map(PathBuf::from).find(|path| path.is_file()) {
            return Some(path);
        }
    }
    let names = [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "brave-browser",
        "microsoft-edge",
    ];
    let found = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|path| path.is_file());
    if found.is_some() {
        return found;
    }
    // Windows: Chrome and Edge live under Program Files, not on PATH.
    #[cfg(target_os = "windows")]
    {
        let candidates: [PathBuf; 5] = [
            PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
            std::env::var("LOCALAPPDATA")
                .map(|local| PathBuf::from(local).join(r"Google\Chrome\Application\chrome.exe"))
                .unwrap_or_default(),
            PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
            PathBuf::from(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
        ];
        if let Some(path) = candidates.iter().map(PathBuf::as_path).find(|path| path.is_file()) {
            return Some(path.to_path_buf());
        }
    }
    None
}

fn chrome_available() -> bool {
    chrome_bin().is_some()
}

/// The user's real Chrome profile directory — the place where their logins,
/// cookies and extensions live. Used only by the explicit `profile: "user"`
/// browser mode; the managed mode never touches it.
///
/// `Err` means an explicit `DOMINION_CHROME_USER_PROFILE` override is set but
/// unusable. Falling back to the operator's real profile in that case would
/// silently hand the agent the wrong browser, so the error must surface.
fn chrome_user_profile() -> Result<Option<PathBuf>, String> {
    if let Ok(path) = std::env::var("DOMINION_CHROME_USER_PROFILE") {
        let path = PathBuf::from(path);
        if path.is_dir() {
            return Ok(Some(path));
        }
        return Err(format!(
            "DOMINION_CHROME_USER_PROFILE 경로가 존재하지 않습니다: {}",
            path.display()
        ));
    }
    #[cfg(target_os = "windows")]
    {
        let local = std::env::var("LOCALAPPDATA").ok();
        if let Some(local) = local {
            let path = PathBuf::from(local).join("Google").join("Chrome").join("User Data");
            if path.is_dir() {
                return Ok(Some(path));
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var("HOME").ok();
        if let Some(home) = home {
            let path = PathBuf::from(home)
                .join("Library").join("Application Support").join("Google").join("Chrome");
            if path.is_dir() {
                return Ok(Some(path));
            }
        }
    }
    Ok(None)
}

fn devtools_port(profile: &Path) -> Option<u16> {
    let text = std::fs::read_to_string(profile.join("DevToolsActivePort")).ok()?;
    text.lines().next()?.trim().parse().ok()
}

/// Explicit debug-port override for environments where Chrome does not write
/// the DevToolsActivePort file (Windows sometimes skips it).
fn env_debug_port() -> Option<u16> {
    std::env::var("DOMINION_BROWSER_DEBUG_PORT")
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Probe well-known local debug ports when the profile's DevToolsActivePort
/// file is missing. Returns the first port whose CDP endpoint responds.
async fn probe_debug_port() -> Option<u16> {
    for port in [9222u16, 9223, 9224] {
        if port_is_ready(port).await {
            return Some(port);
        }
    }
    None
}

async fn wait_for_port(profile: &Path, child: &mut Child) -> Result<u16, String> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(port) = devtools_port(profile) {
            let ready = reqwest::get(format!("http://127.0.0.1:{port}/json/version"))
                .await
                .map(|response| response.status().is_success())
                .unwrap_or(false);
            if ready {
                return Ok(port);
            }
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!(
                "브라우저가 실행 중 종료되었습니다 (exit {status}). Chrome 원격 디버깅을 사용할 수 없습니다."
            ));
        }
        if tokio::time::Instant::now() > deadline {
            return Err("브라우저 원격 디버깅 포트를 열지 못했습니다.".into());
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
}

async fn port_is_ready(port: u16) -> bool {
    reqwest::get(format!("http://127.0.0.1:{port}/json/version"))
        .await
        .map(|response| response.status().is_success())
        .unwrap_or(false)
}

/// `user_profile=true` attaches to (or launches) the user's real Chrome
/// profile so existing logins carry over; `false` keeps the isolated managed
/// profile. The user profile is never deleted, never killed on close, and
/// only ever touched by an explicit request.
async fn ensure_session(data_dir: &Path, user_profile: bool) -> Result<u16, String> {
    if let Ok(mut guard) = session().lock() {
        if let Some(existing) = guard.as_mut() {
            let alive = match &mut existing.child {
                // Attached session: no owned process to poll; the port check
                // below revalidates on every reuse path anyway.
                None => true,
                Some(child) => child.try_wait().ok().flatten().is_none(),
            };
            if alive {
                return Ok(existing.port);
            }
            *guard = None;
        }
    }
    let bin = chrome_bin().ok_or(
        "Chrome 또는 Chromium을 찾을 수 없습니다. DOMINION_CHROME 환경 변수로 실행 파일을 지정할 수 있습니다.",
    )?;
    let profile = if user_profile {
        match chrome_user_profile() {
            Err(message) => return Err(message),
            Ok(None) => {
                return Err(
                    "사용자 Chrome 프로필을 찾을 수 없습니다. DOMINION_CHROME_USER_PROFILE 환경 변수로 경로를 지정할 수 있습니다.".into(),
                )
            }
            Ok(Some(path)) => path,
        }
    } else {
        data_dir.join("browser-profile")
    };
    // An instance the user (or a previous DOMINION run) already started with
    // a debug port is reused as-is; we never kill a browser we do not own.
    if user_profile {
        // Priority: DevToolsActivePort file → env override → probe common ports.
        let discovered = devtools_port(&profile).or_else(env_debug_port);
        if let Some(port) = discovered {
            if port_is_ready(port).await {
                if let Ok(mut guard) = session().lock() {
                    *guard = Some(Session {
                        child: None,
                        port,
                        profile,
                        managed: false,
                        owned_tabs: HashMap::new(),
                    });
                }
                return Ok(port);
            }
        }
        // Async fallback: probe well-known debug ports (9222 etc.) when the
        // profile's DevToolsActivePort file is missing or stale.
        if let Some(port) = probe_debug_port().await {
            if let Ok(mut guard) = session().lock() {
                *guard = Some(Session {
                    child: None,
                    port,
                    profile,
                    managed: false,
                    owned_tabs: HashMap::new(),
                });
            }
            return Ok(port);
        }
    } else {
        std::fs::create_dir_all(&profile).map_err(|error| error.to_string())?;
        let _ = std::fs::remove_file(profile.join("DevToolsActivePort"));
    }
    let mut command = Command::new(&bin);
    command
        .arg("--remote-debugging-port=0")
        .arg("--remote-debugging-address=127.0.0.1")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-dev-shm-usage");
    if user_profile {
        // Headed: the user asked for their own browser; hiding it defeats the
        // point and they may want to intervene.
        command.arg("--window-size=1280,900");
    } else {
        command.args([
            "--headless=new",
            "--disable-background-networking",
            "--disable-gpu",
            "--hide-scrollbars",
            "--window-size=1280,900",
        ]);
    }
    let mut child = command
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("about:blank")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("브라우저 실행 실패: {error}"))?;
    let port = match wait_for_port(&profile, &mut child).await {
        Ok(port) => port,
        Err(error) => {
            let _ = child.kill();
            if user_profile {
                return Err(format!(
                    "{error} 이 프로필로 Chrome이 이미 실행 중일 수 있습니다. Chrome을 완전히 닫은 뒤 다시 시도하거나, Chrome을 --remote-debugging-port 옵션과 함께 실행하면 DOMINION이 기존 인스턴스에 연결합니다."
                ));
            }
            return Err(error);
        }
    };
    if let Ok(mut guard) = session().lock() {
        *guard = Some(Session {
            child: Some(child),
            port,
            profile,
            managed: !user_profile,
            owned_tabs: HashMap::new(),
        });
    }
    Ok(port)
}

fn select_owned_target(targets: &Value, target_id: Option<&str>) -> Option<Value> {
    let target_id=target_id?;
    targets.as_array()?.iter().find(|page|
        page["type"]=="page"
        && page["id"].as_str()==Some(target_id)
        && page["webSocketDebuggerUrl"].is_string()).cloned()
}

async fn page_target(port: u16, owner_id: &str) -> Result<Value, String> {
    if owner_id.trim().is_empty() {
        return Err("브라우저 탭을 사용할 작업 세션 ID가 필요합니다.".into());
    }
    let client = reqwest::Client::new();
    let targets = client
        .get(format!("http://127.0.0.1:{port}/json/list"))
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|error| format!("브라우저 대상 조회 실패: {error}"))?
        .error_for_status()
        .map_err(|error| format!("브라우저 대상 HTTP 오류: {error}"))?
        .json::<Value>()
        .await
        .map_err(|error| format!("브라우저 대상 응답 오류: {error}"))?;
    let owned_id=session().lock().map_err(|_|"브라우저 세션 잠금 오류")?
        .as_ref().and_then(|s|s.owned_tabs.get(owner_id).cloned());
    if let Some(page)=select_owned_target(&targets,owned_id.as_deref()) {
        return Ok(page);
    }
    // A lost tab is not a license to switch to another agent's first tab.
    // Create a new page and atomically assign its CDP target to this owner.
    let created = client
        .put(format!("http://127.0.0.1:{port}/json/new?about:blank"))
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|error| format!("브라우저 탭 생성 실패: {error}"))?
        .error_for_status()
        .map_err(|error| format!("브라우저 탭 HTTP 오류: {error}"))?
        .json::<Value>()
        .await
        .map_err(|error| format!("브라우저 탭 응답 오류: {error}"))?;
    let id=created["id"].as_str().ok_or("새 브라우저 탭 ID가 없습니다.")?;
    if !created["webSocketDebuggerUrl"].is_string() {
        return Err("브라우저 페이지 WebSocket 주소가 없습니다.".into());
    }
    let mut guard=session().lock().map_err(|_|"브라우저 세션 잠금 오류")?;
    let running=guard.as_mut().ok_or("브라우저 세션이 종료되었습니다.")?;
    if running.port!=port {
        return Err("브라우저 세션이 변경되었습니다.".into());
    }
    running.owned_tabs.insert(owner_id.to_string(),id.to_string());
    Ok(created)
}

async fn cdp(ws_url: &str, method: &str, params: Value) -> Result<Value, String> {
    let (mut socket, _) = tokio::time::timeout(
        Duration::from_secs(15),
        tokio_tungstenite::connect_async(ws_url),
    )
    .await
    .map_err(|_| "브라우저 DevTools 연결 시간 초과".to_string())?
    .map_err(|error| format!("브라우저 DevTools 연결 실패: {error}"))?;
    let payload = json!({ "id": 1, "method": method, "params": params }).to_string();
    socket
        .send(Message::Text(payload.into()))
        .await
        .map_err(|error| format!("브라우저 명령 전송 실패: {error}"))?;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(45);
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(format!("브라우저 명령 시간 초과: {method}"));
        }
        let message = tokio::time::timeout(remaining, socket.next())
            .await
            .map_err(|_| format!("브라우저 명령 시간 초과: {method}"))?;
        match message {
            Some(Ok(Message::Text(text))) => {
                let value: Value = match serde_json::from_str(&text) {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                if value["id"] != 1 {
                    continue;
                }
                let _ = socket.close(None).await;
                if let Some(error) = value.get("error") {
                    return Err(format!(
                        "브라우저 오류: {}",
                        error["message"].as_str().unwrap_or("알 수 없는 오류")
                    ));
                }
                return Ok(value["result"].clone());
            }
            Some(Ok(_)) => continue,
            Some(Err(error)) => return Err(format!("브라우저 DevTools 오류: {error}")),
            None => return Err("브라우저 DevTools 연결이 닫혔습니다.".into()),
        }
    }
}

async fn evaluate(ws_url: &str, expression: &str) -> Result<Value, String> {
    let result = cdp(
        ws_url,
        "Runtime.evaluate",
        json!({
            "expression": expression,
            "returnByValue": true,
            "awaitPromise": true,
        }),
    )
    .await?;
    if let Some(exception) = result.get("exceptionDetails") {
        return Err(format!(
            "페이지 스크립트 오류: {}",
            exception["text"].as_str().unwrap_or("알 수 없는 오류")
        ));
    }
    Ok(result["result"]["value"].clone())
}

async fn navigate(ws_url: &str, url: &str) -> Result<Value, String> {
    cdp(ws_url, "Page.enable", json!({})).await?;
    let result = cdp(ws_url, "Page.navigate", json!({ "url": url })).await?;
    if let Some(error) = result["errorText"].as_str().filter(|text| !text.is_empty()) {
        return Err(format!("페이지 이동 실패: {error}"));
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let state = evaluate(ws_url, "document.readyState").await?;
        if state.as_str() == Some("complete") {
            return Ok(json!({
                "url": evaluate(ws_url, "location.href").await?.as_str().unwrap_or(url),
                "title": evaluate(ws_url, "document.title").await?,
            }));
        }
        if tokio::time::Instant::now() > deadline {
            return Err("페이지 로딩 시간이 초과되었습니다.".into());
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
}

const OBSERVE_SCRIPT: &str = r#"(() => {
  const selector = 'a,button,input,textarea,select,[role=button],[role=link],[contenteditable=true]';
  const elements = [...document.querySelectorAll(selector)].filter((element) => {
    const rect = element.getBoundingClientRect();
    const style = getComputedStyle(element);
    return rect.width > 0 && rect.height > 0 && style.visibility !== 'hidden' && style.display !== 'none';
  }).slice(0, 150).map((element, index) => {
    element.setAttribute('data-dominion-idx', String(index));
    const text = (element.innerText || element.value || element.getAttribute('placeholder') || '').trim().replace(/\s+/g, ' ').slice(0, 120);
    const label = (element.getAttribute('aria-label') || element.getAttribute('name') || '').slice(0, 80);
    return {
      index,
      tag: element.tagName.toLowerCase(),
      type: element.getAttribute('type') || '',
      label,
      text,
      href: element.getAttribute('href') || '',
      disabled: Boolean(element.disabled),
    };
  });
  return {
    title: document.title,
    url: location.href,
    text: (document.body ? document.body.innerText : '').slice(0, 12000),
    elements,
  };
})()"#;

fn element_index(args: &Value) -> Result<u64, String> {
    args["index"]
        .as_u64()
        .ok_or_else(|| "index 인자가 필요합니다.".to_string())
}

fn element_script(index: u64, body: &str) -> String {
    format!(
        "(() => {{ const el = document.querySelector('[data-dominion-idx=\"{index}\"]'); if (!el) return {{ ok: false, error: '요소를 찾을 수 없습니다. 먼저 observe를 실행하세요.' }}; {body} }})()"
    )
}

async fn observe(ws_url: &str) -> Result<Value, String> {
    let value = evaluate(ws_url, OBSERVE_SCRIPT).await?;
    if value.is_null() {
        return Err("페이지 관찰 결과가 비어 있습니다.".into());
    }
    Ok(json!({
        "title": value["title"],
        "url": value["url"],
        "text": value["text"],
        "elements": value["elements"],
        "elementCount": value["elements"].as_array().map(Vec::len).unwrap_or(0),
    }))
}

async fn click(ws_url: &str, index: u64) -> Result<Value, String> {
    let script = element_script(
        index,
        "el.scrollIntoView({ block: 'center', inline: 'center' }); el.focus(); el.click(); return { ok: true, tag: el.tagName.toLowerCase(), text: (el.innerText || el.value || '').trim().slice(0, 120) };",
    );
    let value = evaluate(ws_url, &script).await?;
    if value["ok"] != true {
        return Err(value["error"].as_str().unwrap_or("클릭에 실패했습니다.").into());
    }
    Ok(json!({ "clicked": true, "index": index, "tag": value["tag"], "text": value["text"] }))
}

async fn type_text(ws_url: &str, index: u64, text: &str) -> Result<Value, String> {
    let literal = serde_json::to_string(text).map_err(|error| error.to_string())?;
    let script = element_script(
        index,
        &format!(
            "el.scrollIntoView({{ block: 'center', inline: 'center' }}); el.focus(); const text = {literal}; if (el.isContentEditable) {{ el.innerText = text; }} else {{ const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype; const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set; if (setter) setter.call(el, text); else el.value = text; }} el.dispatchEvent(new Event('input', {{ bubbles: true }})); el.dispatchEvent(new Event('change', {{ bubbles: true }})); return {{ ok: true, value: (el.value || el.innerText || '').slice(0, 200) }};"
        ),
    );
    let value = evaluate(ws_url, &script).await?;
    if value["ok"] != true {
        return Err(value["error"].as_str().unwrap_or("입력에 실패했습니다.").into());
    }
    Ok(json!({ "typed": true, "index": index, "value": value["value"] }))
}

async fn press(ws_url: &str, key: &str) -> Result<Value, String> {
    let (code, key_code) = match key {
        "Enter" => ("Enter", 13),
        "Escape" => ("Escape", 27),
        "Tab" => ("Tab", 9),
        "ArrowUp" => ("ArrowUp", 38),
        "ArrowDown" => ("ArrowDown", 40),
        "ArrowLeft" => ("ArrowLeft", 37),
        "ArrowRight" => ("ArrowRight", 39),
        "Backspace" => ("Backspace", 8),
        _ => return Err(format!("지원하지 않는 키입니다: {key}")),
    };
    let params = json!({
        "type": "keyDown",
        "key": key,
        "code": code,
        "windowsVirtualKeyCode": key_code,
        "nativeVirtualKeyCode": key_code,
    });
    cdp(ws_url, "Input.dispatchKeyEvent", params.clone()).await?;
    let mut up = params;
    up["type"] = json!("keyUp");
    cdp(ws_url, "Input.dispatchKeyEvent", up).await?;
    Ok(json!({ "pressed": key }))
}

async fn screenshot(ws_url: &str, workspace: &Path) -> Result<Value, String> {
    let result = cdp(
        ws_url,
        "Page.captureScreenshot",
        json!({ "format": "png", "captureBeyondViewport": false }),
    )
    .await?;
    let encoded = result["data"]
        .as_str()
        .ok_or("스크린샷 데이터가 없습니다.")?;
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|error| format!("스크린샷 디코딩 실패: {error}"))?;
    let dir = workspace.join(".dominion").join("browser");
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let path = dir.join(format!(
        "screenshot-{}.png",
        chrono::Utc::now().format("%Y%m%d-%H%M%S-%3f")
    ));
    std::fs::write(&path, &bytes).map_err(|error| error.to_string())?;
    Ok(json!({
        "path": path.to_string_lossy(),
        "bytes": bytes.len(),
    }))
}

async fn close_owner(owner_id: &str) -> Value {
    let (tab,port,last_owner)=match session().lock() {
        Ok(mut guard)=>{
            let Some(current)=guard.as_mut() else {
                return json!({"closed":false});
            };
            let tab=current.owned_tabs.remove(owner_id);
            (tab,current.port,current.owned_tabs.is_empty())
        },
        Err(_)=>return json!({"closed":false}),
    };
    if let Some(id)=tab.as_deref() {
        // The CDP close endpoint is local. Failure to close a vanished target
        // does not grant access to another owner's tab.
        let _=reqwest::Client::new()
            .get(format!("http://127.0.0.1:{port}/json/close/{id}"))
            .timeout(Duration::from_secs(5)).send().await;
    }
    if last_owner {
        if let Ok(mut guard)=session().lock() {
            if let Some(mut current)=guard.take() {
                // Only a browser DOMINION itself launched is closed. An
                // attached session (the user's own Chrome) is left running,
                // and a user profile's files are never modified.
                if let Some(child) = current.child.as_mut() {
                    let _=child.kill();
                    let _=child.wait();
                }
                if current.managed {
                    let _=std::fs::remove_file(current.profile.join("DevToolsActivePort"));
                }
            }
        }
    }
    json!({"closed":tab.is_some()})
}

/// Backwards-compatible default for trusted direct calls. Agent tools use
/// execute_for_owner with their agent and session identity.
pub async fn execute(
    action: &str,
    args: &Value,
    data_dir: &Path,
    workspace: &Path,
) -> Result<Value, String> {
    execute_for_owner(action,args,data_dir,workspace,"direct-browser").await
}

/// One stable CDP page belongs to one agent/session pair. All actions are
/// serialized until their result arrives; a different owner cannot borrow
/// either its target or the element indices returned by observe.
pub async fn execute_for_owner(
    action: &str,
    args: &Value,
    data_dir: &Path,
    workspace: &Path,
    owner_id: &str,
) -> Result<Value, String> {
    let _action_guard=BROWSER_ACTION_LOCK.lock().await;
    let user_profile = args["profile"] == "user";
    match action {
        "status" => {
            let mut running = false;
            let mut port = None;
            let mut attached = false;
            {
                // Synchronous snapshot only: the std mutex guard must not be
                // held across an await (axum handlers must be Send).
                if let Ok(mut guard) = session().lock() {
                    if let Some(current) = guard.as_mut() {
                        let alive = match &mut current.child {
                            // Attached browser: assume alive here and
                            // revalidate the port after the lock is released.
                            None => {
                                attached = true;
                                true
                            }
                            Some(child) => child.try_wait().ok().flatten().is_none(),
                        };
                        if alive {
                            running = true;
                            port = Some(current.port);
                        } else {
                            *guard = None;
                        }
                    }
                }
            }
            if attached {
                if let Some(p) = port {
                    if !port_is_ready(p).await {
                        // The user's browser closed; drop the stale attach.
                        if let Ok(mut guard) = session().lock() {
                            if let Some(current) = guard.as_mut() {
                                if current.child.is_none() {
                                    *guard = None;
                                }
                            }
                        }
                        running = false;
                        port = None;
                        attached = false;
                    }
                }
            }
            return Ok(json!({
                "available": chrome_available(),
                "running": running,
                "attached": attached,
                "port": port,
                "userProfileAvailable": chrome_user_profile().map(|profile| profile.is_some()).unwrap_or(false),
                "browser": chrome_bin().map(|path| path.to_string_lossy().to_string()),
            }));
        }
        "close" => return Ok(close_owner(owner_id).await),
        _ => {}
    }
    let port = ensure_session(data_dir, user_profile).await?;
    let target = page_target(port,owner_id).await?;
    let ws_url = target["webSocketDebuggerUrl"]
        .as_str()
        .ok_or("브라우저 페이지 WebSocket 주소가 없습니다.")?;
    match action {
        "open" => {
            let url = args["url"]
                .as_str()
                .filter(|value| !value.trim().is_empty())
                .ok_or("url 인자가 필요합니다.")?;
            let mut result = navigate(ws_url, url).await?;
            result["targetId"] = target["id"].clone();
            Ok(result)
        }
        "observe" => {
            let mut snapshot = observe(ws_url).await?;
            snapshot["targetId"] = target["id"].clone();
            Ok(snapshot)
        }
        "click" => click(ws_url, element_index(args)?).await,
        "type" => {
            let text = args["text"].as_str().ok_or("text 인자가 필요합니다.")?;
            type_text(ws_url, element_index(args)?, text).await
        }
        "press" => {
            let key = args["key"].as_str().ok_or("key 인자가 필요합니다.")?;
            press(ws_url, key).await
        }
        "screenshot" => screenshot(ws_url, workspace).await,
        other => Err(format!(
            "지원하지 않는 브라우저 동작입니다: {other} (status, open, observe, click, type, press, screenshot, close)"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn element_script_quotes_the_index() {
        let script = element_script(3, "return { ok: true };");
        assert!(script.contains("data-dominion-idx=\"3\""));
        assert!(script.contains("return { ok: true };"));
    }

    #[tokio::test]
    async fn controls_a_local_page_end_to_end() {
        let dir = std::env::temp_dir().join(format!(
            "dominion-browser-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let status = execute("status", &json!({}), &dir, &dir).await.unwrap();
        if status["available"] != true {
            return;
        }
        let html = "<html><head><title>Start</title></head><body><h1>Hello</h1><button onclick=\"document.title='Clicked'\">Press me</button><input id='n'></body></html>";
        use base64::Engine;
        let url = format!(
            "data:text/html;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(html)
        );
        let opened = execute("open", &json!({ "url": url }), &dir, &dir)
            .await
            .unwrap();
        assert_eq!(opened["title"], "Start");
        let snapshot = execute("observe", &json!({}), &dir, &dir).await.unwrap();
        let button = snapshot["elements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|element| element["text"] == "Press me")
            .expect("button element")
            .clone();
        let index = button["index"].as_u64().unwrap();
        execute("click", &json!({ "index": index }), &dir, &dir)
            .await
            .unwrap();
        let after = execute("observe", &json!({}), &dir, &dir).await.unwrap();
        assert_eq!(after["title"], "Clicked");
        let input = after["elements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|element| element["tag"] == "input")
            .expect("input element")["index"]
            .as_u64()
            .unwrap();
        execute(
            "type",
            &json!({ "index": input, "text": "dominion" }),
            &dir,
            &dir,
        )
        .await
        .unwrap();
        let typed = execute("observe", &json!({}), &dir, &dir).await.unwrap();
        assert!(typed["elements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|element| element["text"] == "dominion"));
        let shot = execute("screenshot", &json!({}), &dir, &dir)
            .await
            .unwrap();
        assert!(std::path::Path::new(shot["path"].as_str().unwrap()).is_file());
        assert!(shot["bytes"].as_u64().unwrap() > 0);
        execute("close", &json!({}), &dir, &dir).await.unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn browser_page_selection_requires_matching_owner_target() {
        let tabs=json!([
            {"type":"page","id":"agent-a","webSocketDebuggerUrl":"ws://a"},
            {"type":"page","id":"agent-b","webSocketDebuggerUrl":"ws://b"},
            {"type":"other","id":"agent-c","webSocketDebuggerUrl":"ws://c"}
        ]);
        assert_eq!(select_owned_target(&tabs,Some("agent-a")).unwrap()["id"],"agent-a");
        assert_eq!(select_owned_target(&tabs,Some("agent-b")).unwrap()["id"],"agent-b");
        assert!(select_owned_target(&tabs,Some("agent-c")).is_none());
        assert!(select_owned_target(&tabs,Some("missing")).is_none());
        assert!(select_owned_target(&tabs,None).is_none());
    }

    #[test]
    fn observe_script_collects_interactive_elements() {
        assert!(OBSERVE_SCRIPT.contains("document.querySelectorAll"));
        assert!(OBSERVE_SCRIPT.contains("data-dominion-idx"));
        assert!(OBSERVE_SCRIPT.contains("elements"));
    }

    // --- debug port discovery (env override + probe fallback) ---

    /// Env vars are process-global; serialize the tests that touch them so
    /// they cannot race with each other.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn env_debug_port_parses_override() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        std::env::remove_var("DOMINION_BROWSER_DEBUG_PORT");
        assert_eq!(env_debug_port(), None, "unset env → None");

        std::env::set_var("DOMINION_BROWSER_DEBUG_PORT", "9333");
        assert_eq!(env_debug_port(), Some(9333));

        std::env::set_var("DOMINION_BROWSER_DEBUG_PORT", "  9444  ");
        assert_eq!(env_debug_port(), Some(9444), "surrounding whitespace trimmed");

        std::env::set_var("DOMINION_BROWSER_DEBUG_PORT", "not-a-number");
        assert_eq!(env_debug_port(), None, "unparseable → None");

        std::env::set_var("DOMINION_BROWSER_DEBUG_PORT", "70000");
        assert_eq!(env_debug_port(), None, "out of u16 range → None");

        std::env::remove_var("DOMINION_BROWSER_DEBUG_PORT");
    }

    /// Spawn a throwaway HTTP listener that answers any request with 200,
    /// enough for `port_is_ready` to treat the port as a live CDP endpoint.
    fn spawn_cdp_stub(port: u16) -> Option<std::thread::JoinHandle<()>> {
        let listener = std::net::TcpListener::bind(("127.0.0.1", port)).ok()?;
        let handle = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if let Ok(mut stream) = stream {
                    // Drain the request head so the client does not block,
                    // then answer. Content is irrelevant to port_is_ready.
                    let mut buf = [0u8; 256];
                    let _ = std::io::Read::read(&mut stream, &mut buf);
                    let _ = std::io::Write::write_all(
                        &mut stream,
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                    );
                }
            }
        });
        Some(handle)
    }

    #[tokio::test]
    async fn probe_debug_port_finds_listening_stub() {
        // 9222 may be occupied by a real browser on this machine; if so, skip
        // rather than fail (same skip pattern as controls_a_local_page_end_to_end).
        let Some(_stub) = spawn_cdp_stub(9222) else { return };
        let probed = probe_debug_port().await;
        assert_eq!(probed, Some(9222), "stub on 9222 must be discovered");
    }

    #[tokio::test]
    async fn probe_debug_port_returns_none_when_nothing_listens() {
        // Only run when none of the well-known ports is reachable, so a real
        // browser on this machine cannot break the assertion.
        let all_down = [9222u16, 9223, 9224]
            .iter()
            .all(|port| std::net::TcpStream::connect(("127.0.0.1", *port)).is_err());
        if !all_down {
            return;
        }
        assert_eq!(probe_debug_port().await, None);
    }

}
