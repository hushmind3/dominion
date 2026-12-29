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
    /// True when the browser window is visible to the owner (their own Chrome
    /// or the interactive login window).
    headed: bool,
    /// CDP tab IDs are owned by the initiating agent/session. Never select
    /// the first arbitrary tab: another agent may be operating there.
    owned_tabs: HashMap<String,String>,
}

struct PendingLogin {
    id: String,
    url: String,
    host: String,
    reason: String,
    owner: String,
    started_at: std::time::Instant,
    sender: Option<tokio::sync::oneshot::Sender<bool>>,
}

static PENDING_LOGIN: OnceLock<Mutex<Option<PendingLogin>>> = OnceLock::new();

fn login_cell() -> &'static Mutex<Option<PendingLogin>> {
    PENDING_LOGIN.get_or_init(|| Mutex::new(None))
}

fn login_target(raw: &str) -> Result<(String, String), String> {
    let url = reqwest::Url::parse(raw.trim()).map_err(|_| "로그인할 주소 형식이 올바르지 않습니다.".to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("로그인 창은 http 또는 https 주소만 열 수 있습니다.".into());
    }
    let host = url.host_str().map(|host| host.to_ascii_lowercase()).filter(|host| !host.is_empty())
        .ok_or("로그인할 주소에 호스트가 없습니다.")?;
    Ok((url.to_string(), host))
}

/// Current pending interactive-login request shown as a popup in the web UI.
pub fn pending_login() -> Option<Value> {
    let mut guard = login_cell().lock().ok()?;
    if guard.as_ref().is_some_and(|pending| pending.started_at.elapsed() > Duration::from_secs(900)) {
        *guard = None;
        return None;
    }
    guard.as_ref().map(|pending| json!({
        "id": pending.id,
        "url": pending.url,
        "host": pending.host,
        "reason": pending.reason,
        "startedAt": pending.started_at.elapsed().as_secs(),
    }))
}

/// Resolve the pending interactive login. Returns the delivered decision so
/// the UI can tell a real completion from a stale/already-handled popup.
pub fn resolve_login_handoff(id: &str, allow: bool) -> Result<Value, String> {
    let mut guard = login_cell().lock().map_err(|_| "로그인 대기 상태를 읽지 못했습니다.".to_string())?;
    let Some(pending) = guard.as_mut() else {
        return Err("진행 중인 로그인 요청이 없습니다.".into());
    };
    if pending.id != id {
        return Err("이미 지난 로그인 요청입니다.".into());
    }
    let delivered = pending.sender.take().is_some_and(|sender| sender.send(allow).is_ok());
    let host = pending.host.clone();
    *guard = None;
    Ok(json!({"ok": true, "id": id, "completed": allow, "host": host, "delivered": delivered}))
}

fn register_pending_login(
    id: String,
    url: String,
    host: String,
    reason: String,
    owner: String,
    sender: tokio::sync::oneshot::Sender<bool>,
) -> Result<(), String> {
    let mut guard = login_cell().lock().map_err(|_| "로그인 대기 상태를 저장하지 못했습니다.".to_string())?;
    if let Some(existing) = guard.as_ref() {
        if existing.started_at.elapsed() < Duration::from_secs(900) {
            return Err("이미 진행 중인 로그인 창 요청이 있습니다. 열린 창이나 팝업에서 완료 또는 취소를 눌러 주세요.".into());
        }
    }
    *guard = Some(PendingLogin {
        id, url, host, reason, owner,
        started_at: std::time::Instant::now(),
        sender: Some(sender),
    });
    Ok(())
}

fn clear_login_if(id: &str) {
    if let Ok(mut guard) = login_cell().lock() {
        if guard.as_ref().is_some_and(|pending| pending.id == id) {
            *guard = None;
        }
    }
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
    ensure_session_mode(data_dir, user_profile, false).await
}

/// `headed_login=true` opens the isolated persistent profile in a visible
/// window so the owner can complete login/signup/2FA; cookies stay in that
/// profile and later browser_control calls reuse the same logged-in session.
async fn ensure_session_mode(data_dir: &Path, user_profile: bool, headed_login: bool) -> Result<u16, String> {
    if let Ok(mut guard) = session().lock() {
        if let Some(existing) = guard.as_mut() {
            let alive = match &mut existing.child {
                // Attached session: no owned process to poll; the port check
                // below revalidates on every reuse path anyway.
                None => true,
                Some(child) => child.try_wait().ok().flatten().is_none(),
            };
            if alive && !(headed_login && existing.managed && !existing.headed) {
                return Ok(existing.port);
            }
            if alive && existing.managed && !existing.headed {
                // Replace a running headless managed browser with the visible
                // login window on the same persistent profile.
                if let Some(mut current) = guard.take() {
                    if let Some(child) = current.child.as_mut() {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                    let _ = std::fs::remove_file(current.profile.join("DevToolsActivePort"));
                }
            } else {
                *guard = None;
            }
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
                        headed: true,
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
                    headed: true,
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
    if user_profile || headed_login {
        // Headed: the owner needs to see and interact with the window.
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
            headed: user_profile || headed_login,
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

/// Runs a sequence of CDP commands on one websocket and returns their results
/// in order. A click is three commands (move/press/release) and a key press is
/// two; sending them over one connection keeps the sequence whole even when the
/// page is re-rendering around it.
async fn cdp_batch(ws_url: &str, commands: &[(&str, Value)]) -> Result<Vec<Value>, String> {
    if commands.is_empty() {
        return Ok(Vec::new());
    }
    let (mut socket, _) = tokio::time::timeout(
        Duration::from_secs(15),
        tokio_tungstenite::connect_async(ws_url),
    )
    .await
    .map_err(|_| "브라우저 DevTools 연결 시간 초과".to_string())?
    .map_err(|error| format!("브라우저 DevTools 연결 실패: {error}"))?;
    for (offset, (method, params)) in commands.iter().enumerate() {
        let payload = json!({ "id": offset + 1, "method": method, "params": params }).to_string();
        socket
            .send(Message::Text(payload.into()))
            .await
            .map_err(|error| format!("브라우저 명령 전송 실패: {error}"))?;
    }
    let mut results: Vec<Option<Value>> = vec![None; commands.len()];
    let mut remaining = commands.len();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(45);
    while remaining > 0 {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return Err("브라우저 명령 시간 초과".into());
        }
        let message = tokio::time::timeout(left, socket.next())
            .await
            .map_err(|_| "브라우저 명령 시간 초과".to_string())?;
        match message {
            Some(Ok(Message::Text(text))) => {
                let value: Value = match serde_json::from_str(&text) {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                let slot = match value["id"].as_u64() {
                    Some(id) => match (id as usize).checked_sub(1) {
                        Some(slot) if slot < commands.len() => slot,
                        _ => continue,
                    },
                    None => continue,
                };
                if let Some(error) = value.get("error") {
                    return Err(format!(
                        "브라우저 오류: {}",
                        error["message"].as_str().unwrap_or("알 수 없는 오류")
                    ));
                }
                if results[slot].is_none() {
                    remaining -= 1;
                }
                results[slot] = Some(value["result"].clone());
            }
            Some(Ok(_)) => continue,
            Some(Err(error)) => return Err(format!("브라우저 DevTools 오류: {error}")),
            None => return Err("브라우저 DevTools 연결이 닫혔습니다.".into()),
        }
    }
    let _ = socket.close(None).await;
    Ok(results
        .into_iter()
        .map(|item| item.unwrap_or(Value::Null))
        .collect())
}

async fn cdp(ws_url: &str, method: &str, params: Value) -> Result<Value, String> {
    let mut results = cdp_batch(ws_url, &[(method, params)]).await?;
    Ok(results.pop().unwrap_or(Value::Null))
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

// ---------------------------------------------------------------------------
// Page-side helpers.
//
// Every action runs inside the page. The helpers below are installed once per
// document under `window.__dominion`:
//   * elements observed in one snapshot are registered with a stable index, so
//     a later click/type reaches the same element even after the SPA re-renders
//     around it (a dead element is reported instead of silently hitting another
//     one), and open shadow roots are searched too (Lit/web-component UIs);
//   * clicks are hit-tested (occluding overlay, disabled state, zero-size
//     element) before a real pointer event is dispatched at their coordinates;
//   * typing goes through native insertion events so Angular/React/Lit form
//     controls see the change and enable their save buttons.
// ---------------------------------------------------------------------------
const DOMINION_JS: &str = r##"(() => {
  const W = window;
  const VERSION = 3;
  if (W.__dominion && W.__dominion.version === VERSION) return W.__dominion;
  const attrOf = (el, name) => (el && el.getAttribute ? (el.getAttribute(name) || '') : '');
  const squish = (value) => String(value == null ? '' : value).replace(/\s+/g, ' ').trim();
  const masked = (el) => {
    const tag = el && el.tagName ? el.tagName.toLowerCase() : '';
    if (tag !== 'input') return false;
    const type = (attrOf(el, 'type') || 'text').toLowerCase();
    if (type === 'password') return true;
    if (attrOf(el, 'data-dominion-secret') === '1') return true;
    const hint = ((attrOf(el, 'autocomplete') || '') + ' ' + (attrOf(el, 'name') || '') + ' ' + (attrOf(el, 'id') || '')).toLowerCase();
    return /(one-time-code|current-password|new-password|totp|otp|2fa|passcode)/.test(hint);
  };
  const visibleText = (el) => {
    if (!el) return '';
    try { if (typeof el.innerText === 'string') return el.innerText; } catch (error) {}
    try { return el.textContent || ''; } catch (error) { return ''; }
  };
  const textOf = (el, limit) => {
    if (!el) return '';
    let text = visibleText(el);
    if (!text && !masked(el)) { try { text = el.value || ''; } catch (error) { text = ''; } }
    if (!text) text = attrOf(el, 'placeholder');
    return squish(text).slice(0, limit || 120);
  };
  // Accessible-name order, close to what Chrome exposes: aria-labelledby,
  // aria-label, a real <label>, placeholder, then name/title as a last hint.
  // `name` first would hide the visible label of a form field.
  const labelOf = (el) => {
    if (!el) return '';
    const root = el.getRootNode ? el.getRootNode() : document;
    const labelledby = attrOf(el, 'aria-labelledby');
    if (labelledby) {
      try {
        const parts = labelledby.split(/\s+/).map((id) => {
          const node = root.getElementById ? root.getElementById(id) : document.getElementById(id);
          return node ? squish(visibleText(node)) : '';
        });
        const joined = squish(parts.join(' '));
        if (joined) return joined.slice(0, 80);
      } catch (error) {}
    }
    const ariaLabel = attrOf(el, 'aria-label');
    if (ariaLabel) return squish(ariaLabel).slice(0, 80);
    const id = el.id;
    if (id) {
      try {
        const escaped = W.CSS && W.CSS.escape ? W.CSS.escape(id) : id;
        const explicit = root.querySelector ? root.querySelector('label[for="' + escaped + '"]') : null;
        if (explicit) return squish(visibleText(explicit)).slice(0, 80);
      } catch (error) {}
    }
    const wrapping = el.closest ? el.closest('label') : null;
    if (wrapping) return squish(visibleText(wrapping)).slice(0, 80);
    const hint = attrOf(el, 'placeholder') || attrOf(el, 'name') || attrOf(el, 'title');
    return squish(hint).slice(0, 80);
  };
  const keyOf = (el) => [el && el.tagName ? el.tagName.toLowerCase() : '', el && el.id ? el.id : '', attrOf(el, 'role'), attrOf(el, 'type'), labelOf(el)].join('|');
  const containsDeep = (outer, inner) => {
    let node = inner;
    while (node) {
      if (node === outer) return true;
      node = node.parentNode || node.host || null;
    }
    return false;
  };
  const elementAt = (x, y) => {
    let el = document.elementFromPoint(x, y);
    while (el && el.shadowRoot) {
      const inner = el.shadowRoot.elementFromPoint(x, y);
      if (!inner || inner === el) break;
      el = inner;
    }
    return el;
  };

  const registry = [];
  const api = { version: VERSION };

  api.reset = () => { registry.length = 0; };
  api.register = (el) => {
    const index = registry.length;
    const slot = typeof WeakRef === 'function' ? new WeakRef(el) : null;
    registry.push({ slot: slot, el: slot ? null : el, key: keyOf(el) });
    try { el.setAttribute('data-dominion-idx', String(index)); } catch (error) {}
    return index;
  };
  api.get = (index) => {
    const entry = registry[index];
    if (!entry) return null;
    const el = entry.slot ? entry.slot.deref() : entry.el;
    if (!el || el.isConnected === false) return null;
    return el;
  };
  api.keyOf = keyOf;
  api.textOf = textOf;
  api.visibleText = visibleText;
  api.labelOf = labelOf;
  api.squish = squish;
  api.describe = (el) => {
    if (!el) return '';
    const tag = el.tagName ? el.tagName.toLowerCase() : String(el.nodeName || '');
    const id = el.id ? '#' + el.id : '';
    const cls = (typeof el.className === 'string' && el.className.trim()) ? '.' + el.className.trim().split(/\s+/).slice(0, 2).join('.') : '';
    const role = attrOf(el, 'role');
    const label = labelOf(el);
    const text = textOf(el, 60);
    return tag + id + cls + (role ? ' role=' + role : '') + (label ? ' "' + label + '"' : '') + (!label && text ? ' "' + text + '"' : '');
  };
  api.rect = (el) => {
    const rect = el.getBoundingClientRect();
    return { x: Math.round(rect.left), y: Math.round(rect.top), width: Math.round(rect.width), height: Math.round(rect.height) };
  };
  api.visible = (el) => {
    if (!el) return false;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return false;
    const style = W.getComputedStyle(el);
    if (!style) return true;
    if (style.visibility === 'hidden' || style.display === 'none') return false;
    // An unset computed opacity (some engines report '') must not read as 0.
    if (style.opacity !== '' && style.opacity != null && Number(style.opacity) === 0) return false;
    return true;
  };
  api.disabled = (el) => {
    if (!el) return true;
    if (el.disabled === true) return true;
    if (attrOf(el, 'aria-disabled') === 'true') return true;
    try { if (el.closest && el.closest('fieldset[disabled]')) return true; } catch (error) {}
    return false;
  };
  api.editable = (el) => {
    if (!el) return false;
    const tag = el.tagName ? el.tagName.toLowerCase() : '';
    if (tag === 'textarea') return el.disabled !== true && el.readOnly !== true;
    if (tag === 'input') {
      const type = (attrOf(el, 'type') || 'text').toLowerCase();
      const writable = ['text', 'search', 'email', 'url', 'tel', 'password', 'number', 'date', 'datetime-local', 'month', 'week', 'time'].indexOf(type) >= 0;
      return writable && el.disabled !== true && el.readOnly !== true;
    }
    if (el.isContentEditable === true || attrOf(el, 'contenteditable') === 'true') return true;
    const role = attrOf(el, 'role');
    return role === 'textbox' || role === 'searchbox';
  };
  api.isFocused = (el) => {
    if (!el) return false;
    try {
      const root = el.getRootNode ? el.getRootNode() : document;
      return (root.activeElement || document.activeElement) === el;
    } catch (error) { return false; }
  };
  api.field = (el) => {
    if (!el) return { value: '', length: 0 };
    const tag = el.tagName ? el.tagName.toLowerCase() : '';
    const hidden = masked(el);
    let raw = '';
    if (tag === 'input' || tag === 'textarea' || tag === 'select') raw = el.value == null ? '' : String(el.value);
    else if (el.isContentEditable) raw = visibleText(el);
    return { value: hidden ? '*'.repeat(Math.min(raw.length, 24)) : raw.slice(0, 400), length: raw.length, masked: hidden, editable: api.editable(el), focused: api.isFocused(el), connected: el.isConnected !== false };
  };
  api.hits = (hit, target) => {
    if (!hit || !target) return false;
    if (hit === target) return true;
    if (containsDeep(target, hit)) return true;
    try { if (hit.closest && hit.closest('label') === target) return true; } catch (error) {}
    return false;
  };
  // Material/Lit form controls often hide the real input (0x0, aria-hidden) and
  // expect the surrounding <label> to be clicked. Click that instead of failing.
  api.clickTarget = (el) => {
    if (!el) return el;
    const rect = el.getBoundingClientRect();
    if (rect.width > 0 && rect.height > 0) return el;
    const wrapping = el.closest ? el.closest('label') : null;
    if (wrapping && api.visible(wrapping)) return wrapping;
    const id = el.id;
    if (id) {
      try {
        const root = el.getRootNode ? el.getRootNode() : document;
        const escaped = W.CSS && W.CSS.escape ? W.CSS.escape(id) : id;
        const explicit = root.querySelector ? root.querySelector('label[for="' + escaped + '"]') : null;
        if (explicit && api.visible(explicit)) return explicit;
      } catch (error) {}
    }
    return el;
  };
  api.findClickPoint = async (el) => {
    const target = api.clickTarget(el);
    const proxy = target === el ? '' : api.describe(target);
    try {
      if (typeof target.scrollIntoViewIfNeeded === 'function') target.scrollIntoViewIfNeeded(false);
      else target.scrollIntoView({ block: 'center', inline: 'center' });
    } catch (error) {}
    await new Promise((resolve) => {
      if (typeof W.requestAnimationFrame === 'function') W.requestAnimationFrame(() => W.requestAnimationFrame(resolve));
      else setTimeout(resolve, 32);
    });
    const rect = target.getBoundingClientRect();
    const vw = W.innerWidth || document.documentElement.clientWidth;
    const vh = W.innerHeight || document.documentElement.clientHeight;
    const left = Math.max(rect.left, 0);
    const top = Math.max(rect.top, 0);
    const right = Math.min(rect.right, vw);
    const bottom = Math.min(rect.bottom, vh);
    if (right - left < 1 || bottom - top < 1) {
      return { ok: false, code: 'offscreen', error: '요소가 화면 안으로 들어오지 않습니다: ' + api.describe(el) };
    }
    const points = [[0.5, 0.5], [0.25, 0.5], [0.75, 0.5], [0.5, 0.25], [0.5, 0.75], [0.12, 0.5], [0.88, 0.5]];
    let blocker = null;
    for (let attempt = 0; attempt < points.length; attempt += 1) {
      const x = left + (right - left) * points[attempt][0];
      const y = top + (bottom - top) * points[attempt][1];
      const hit = elementAt(x, y);
      if (api.hits(hit, target)) {
        return { ok: true, x: Math.round(x * 100) / 100, y: Math.round(y * 100) / 100, width: Math.round(right - left), height: Math.round(bottom - top), proxy: proxy };
      }
      if (!blocker) blocker = hit;
    }
    return {
      ok: false,
      code: 'occluded',
      error: '다른 요소가 클릭을 가로막고 있습니다: ' + (blocker ? api.describe(blocker) : '알 수 없는 요소') + ' — 배너나 팝업을 닫은 뒤 다시 시도하세요.',
      occluder: blocker ? { tag: blocker.tagName ? blocker.tagName.toLowerCase() : '', id: blocker.id || '', role: attrOf(blocker, 'role'), text: textOf(blocker, 80) } : null,
    };
  };
  api.armClick = (el) => {
    api.disarmClick(el);
    el.__dominionClicks = 0;
    el.__dominionClickHandler = () => { el.__dominionClicks = (el.__dominionClicks || 0) + 1; };
    el.addEventListener('click', el.__dominionClickHandler, true);
    return true;
  };
  api.disarmClick = (el) => {
    const count = el.__dominionClicks || 0;
    if (el.__dominionClickHandler) {
      try { el.removeEventListener('click', el.__dominionClickHandler, true); } catch (error) {}
    }
    delete el.__dominionClicks;
    delete el.__dominionClickHandler;
    return count;
  };
  api.armInput = (el) => {
    api.disarmInput(el);
    el.__dominionInputs = 0;
    el.__dominionInputHandler = () => { el.__dominionInputs = (el.__dominionInputs || 0) + 1; };
    el.addEventListener('input', el.__dominionInputHandler, true);
    el.addEventListener('change', el.__dominionInputHandler, true);
    return true;
  };
  api.disarmInput = (el) => {
    const count = el.__dominionInputs || 0;
    if (el.__dominionInputHandler) {
      try {
        el.removeEventListener('input', el.__dominionInputHandler, true);
        el.removeEventListener('change', el.__dominionInputHandler, true);
      } catch (error) {}
    }
    delete el.__dominionInputs;
    delete el.__dominionInputHandler;
    return count;
  };
  api.caretToEnd = (el) => {
    try {
      if (el.isContentEditable) {
        const range = document.createRange();
        range.selectNodeContents(el);
        range.collapse(false);
        const selection = W.getSelection();
        selection.removeAllRanges();
        selection.addRange(range);
        return true;
      }
      if (typeof el.setSelectionRange === 'function') {
        const end = (el.value || '').length;
        el.setSelectionRange(end, end);
        return true;
      }
    } catch (error) {}
    return false;
  };
  api.setValue = (el, text) => {
    const tag = el.tagName ? el.tagName.toLowerCase() : '';
    try { el.focus({ preventScroll: true }); } catch (error) {}
    if (el.isContentEditable) {
      el.textContent = text;
      el.dispatchEvent(new W.InputEvent('input', { bubbles: true, composed: true, inputType: 'insertText', data: text }));
      el.dispatchEvent(new W.Event('change', { bubbles: true, composed: true }));
      return api.field(el);
    }
    if (tag === 'input' || tag === 'textarea' || tag === 'select') {
      const proto = tag === 'textarea' ? W.HTMLTextAreaElement.prototype : tag === 'select' ? W.HTMLSelectElement.prototype : W.HTMLInputElement.prototype;
      const descriptor = Object.getOwnPropertyDescriptor(proto, 'value');
      if (descriptor && descriptor.set) descriptor.set.call(el, text);
      else el.value = text;
      el.dispatchEvent(new W.InputEvent('input', { bubbles: true, composed: true, inputType: 'insertText', data: text }));
      el.dispatchEvent(new W.Event('change', { bubbles: true, composed: true }));
      return api.field(el);
    }
    return { value: '', length: 0, masked: false, editable: false, focused: false };
  };
  api.blur = (el) => {
    try { el.blur(); } catch (error) {}
    return true;
  };
  // Kept on the window so the observed-element registry survives between tool
  // calls: every Runtime.evaluate gets a new scope, not a new document.
  W.__dominion = api;
  return api;
})()"##;

/// Snapshot script: interactive elements across open shadow roots, plus open
/// dialogs, the focused element and truncation flags that SPA screens need.
const SNAPSHOT_SCRIPT: &str = r##"const selector = [
    'a', 'button', 'input', 'textarea', 'select', 'summary',
    '[contenteditable=""]', '[contenteditable="true"]',
    '[role=button]', '[role=link]', '[role=tab]', '[role=menuitem]',
    '[role=menuitemcheckbox]', '[role=menuitemradio]', '[role=option]',
    '[role=checkbox]', '[role=radio]', '[role=switch]', '[role=combobox]',
    '[role=textbox]', '[role=searchbox]', '[role=slider]', '[role=spinbutton]',
    '[role=treeitem]', '[role=dialog]', '[role=alertdialog]', '[role=alert]',
    'input[type=checkbox]', 'label[for]', '[tabindex]:not([tabindex="-1"])'
  ].join(',');
  const limit = 250;
  const collected = [];
  const walk = (root, depth) => {
    if (!root || depth > 6 || collected.length > 2000) return;
    let matches = [];
    try { matches = Array.prototype.slice.call(root.querySelectorAll(selector)); } catch (error) { matches = []; }
    for (let index = 0; index < matches.length; index += 1) collected.push(matches[index]);
    let all = [];
    try { all = Array.prototype.slice.call(root.querySelectorAll('*')); } catch (error) { all = []; }
    for (let index = 0; index < all.length; index += 1) {
      if (all[index].shadowRoot) walk(all[index].shadowRoot, depth + 1);
    }
  };
  const shadowCount = (root, depth) => {
    if (!root || depth > 6) return 0;
    let total = 0;
    let all = [];
    try { all = Array.prototype.slice.call(root.querySelectorAll('*')); } catch (error) { all = []; }
    for (let index = 0; index < all.length; index += 1) {
      if (all[index].shadowRoot) total += 1 + shadowCount(all[index].shadowRoot, depth + 1);
    }
    return total;
  };
  walk(document, 0);
  D.reset();
  const seen = [];
  const elements = [];
  let truncated = false;
  for (let index = 0; index < collected.length; index += 1) {
    const el = collected[index];
    if (seen.indexOf(el) >= 0) continue;
    seen.push(el);
    if (!D.visible(el)) continue;
    if (elements.length >= limit) { truncated = true; break; }
    const tag = el.tagName ? el.tagName.toLowerCase() : '';
    const role = (el.getAttribute('role') || '').slice(0, 40);
    const type = (el.getAttribute('type') || '').toLowerCase();
    const field = D.field(el);
    let href = '';
    try { href = (el.getAttribute('href') || '').slice(0, 300); } catch (error) {}
    const dialog = el.closest ? el.closest('[role=dialog],[role=alertdialog],[aria-modal=true]') : null;
    elements.push({
      index: D.register(el),
      tag: tag,
      type: type,
      role: role,
      label: D.labelOf ? D.labelOf(el) : '',
      name: (el.getAttribute('name') || '').slice(0, 80),
      text: D.textOf(el, 120),
      href: href,
      value: field.value,
      disabled: D.disabled(el),
      readonly: el.readOnly === true || el.getAttribute('aria-readonly') === 'true',
      checked: el.checked === true || el.getAttribute('aria-checked') === 'true',
      expanded: el.getAttribute('aria-expanded') || '',
      selected: el.selected === true || el.getAttribute('aria-selected') === 'true',
      editable: field.editable,
      focused: field.focused,
      inDialog: Boolean(dialog),
    });
  }
  const dialogs = elements.filter((element) => element.role === 'dialog' || element.role === 'alertdialog' || element.role === 'alert').map((element) => ({
    index: element.index,
    role: element.role,
    label: element.label,
    text: element.text,
  }));
  const focusedElement = elements.filter((element) => element.focused)[0] || null;
  const active = document.activeElement;
  const focused = focusedElement
    ? { index: focusedElement.index, tag: focusedElement.tag, label: focusedElement.label, text: focusedElement.text, value: focusedElement.value, editable: focusedElement.editable }
    : (active && active !== document.body ? { index: -1, tag: active.tagName ? active.tagName.toLowerCase() : '', label: active.getAttribute ? (active.getAttribute('aria-label') || '') : '', text: (active.innerText || '').slice(0, 120), value: '', editable: false } : null);
  return {
    title: document.title,
    url: location.href,
    text: D.visibleText(document.body).slice(0, 12000),
    elements: elements,
    elementCount: elements.length,
    truncated: truncated,
    dialogs: dialogs,
    focused: focused,
    shadowRoots: shadowCount(document, 0),
    iframes: document.querySelectorAll('iframe,frame').length,
  };"##;

/// Wraps a page-side body in the shared helper scope. The wrapper is async so
/// scripts can wait for layout/animation frames before measuring coordinates.
fn wrap_script(body: &str) -> String {
    format!("(async () => {{ const D = {}; {body} }})()", DOMINION_JS)
}

fn element_index(args: &Value) -> Result<u64, String> {
    args["index"]
        .as_u64()
        .ok_or_else(|| "index 인자가 필요합니다.".to_string())
}

/// Resolves an observed index against the snapshot registry. A missing or
/// detached element is reported as stale instead of falling back to whatever
/// currently carries the same attribute — after an SPA re-render that would be
/// a different control.
fn element_script(index: u64, body: &str) -> String {
    wrap_script(&format!(
        "const el = D.get({index}); if (!el) return {{ ok: false, stale: true, error: '요소를 찾지 못했습니다. 페이지가 바뀌었을 수 있으니 observe를 다시 실행하고 새 index로 시도하세요.' }}; {body}"
    ))
}

async fn observe(ws_url: &str) -> Result<Value, String> {
    let value = evaluate(ws_url, &wrap_script(SNAPSHOT_SCRIPT)).await?;
    if value.is_null() {
        return Err("페이지 관찰 결과가 비어 있습니다.".into());
    }
    Ok(value)
}

/// Pointer events for one left click: move → press → release, all on a single
/// DevTools connection so a framework cannot observe a half-delivered click.
fn pointer_click_events(x: f64, y: f64) -> Vec<(&'static str, Value)> {
    vec![
        (
            "Input.dispatchMouseEvent",
            json!({"type": "mouseMoved", "x": x, "y": y, "button": "none", "buttons": 0, "pointerType": "mouse"}),
        ),
        (
            "Input.dispatchMouseEvent",
            json!({"type": "mousePressed", "x": x, "y": y, "button": "left", "buttons": 1, "clickCount": 1, "pointerType": "mouse"}),
        ),
        (
            "Input.dispatchMouseEvent",
            json!({"type": "mouseReleased", "x": x, "y": y, "button": "left", "buttons": 0, "clickCount": 1, "pointerType": "mouse"}),
        ),
    ]
}

/// Click preparation: disabled check, scroll + hit test, arm the click probe.
const CLICK_PREPARE: &str = "if (D.disabled(el)) return { ok: false, code: 'disabled', error: '비활성화된 요소입니다: ' + D.describe(el) }; \
     const point = await D.findClickPoint(el); \
     if (!point.ok) return Object.assign({ ok: false }, point); \
     D.armClick(el); \
     return Object.assign({ ok: true }, point, { tag: el.tagName ? el.tagName.toLowerCase() : '', text: D.textOf(el, 120) });";

/// Focus + DOM click fallback when the pointer path could not deliver.
const DOM_CLICK: &str = "el.focus({ preventScroll: true }); el.click(); return { ok: true };";

/// Reads back whether the click actually reached the element.
const CLICK_PROBE: &str = "const received = D.disarmClick(el); \
     return { ok: true, received: received, field: D.field(el), tag: el.tagName ? el.tagName.toLowerCase() : '', text: D.textOf(el, 120) };";

const FOCUS_ONLY: &str = "el.focus({ preventScroll: true }); return { ok: true };";

/// Typing preparation: refuse selects/non-editable controls with a hint, then
/// focus with a pointer click so framework focus handlers run.
const TYPE_PREPARE: &str = "const tag = el.tagName ? el.tagName.toLowerCase() : ''; \
     if (tag === 'select') return { ok: false, code: 'select', error: 'select 요소입니다. click으로 연 뒤 press(ArrowDown/Enter)로 값을 고르세요: ' + D.describe(el) }; \
     if (!D.editable(el)) return { ok: false, code: 'not-editable', error: '입력할 수 없는 요소입니다: ' + D.describe(el) }; \
     if (D.disabled(el)) return { ok: false, code: 'disabled', error: '비활성화된 요소입니다: ' + D.describe(el) }; \
     const point = await D.findClickPoint(el); \
     if (!point.ok) return Object.assign({ ok: false }, point); \
     D.armInput(el); \
     return Object.assign({ ok: true }, point);";

/// Reads back the input/change events the control saw and its new value.
const TYPE_PROBE: &str = "const events = D.disarmInput(el); return { ok: true, events: events, field: D.field(el) };";

/// Modifier bit mask as CDP expects it (Alt=1, Ctrl=2, Meta=4, Shift=8).
fn modifier_bits(args: &Value) -> u32 {
    let mut bits = 0;
    if let Some(list) = args["modifiers"].as_array() {
        for item in list {
            match item.as_str().unwrap_or("").trim().to_lowercase().as_str() {
                "alt" => bits |= 1,
                "ctrl" | "control" => bits |= 2,
                "meta" | "cmd" | "command" | "win" => bits |= 4,
                "shift" => bits |= 8,
                _ => {}
            }
        }
    }
    bits
}

fn modifier_names(bits: u32) -> Vec<&'static str> {
    let mut names = Vec::new();
    if bits & 1 == 1 {
        names.push("alt");
    }
    if bits & 2 == 2 {
        names.push("ctrl");
    }
    if bits & 4 == 4 {
        names.push("meta");
    }
    if bits & 8 == 8 {
        names.push("shift");
    }
    names
}

struct KeySpec {
    key: &'static str,
    code: &'static str,
    key_code: u32,
    text: Option<&'static str>,
}

fn key_spec(key: &str) -> Option<KeySpec> {
    let spec = match key {
        "Enter" => KeySpec { key: "Enter", code: "Enter", key_code: 13, text: Some("\r") },
        "Escape" => KeySpec { key: "Escape", code: "Escape", key_code: 27, text: None },
        "Tab" => KeySpec { key: "Tab", code: "Tab", key_code: 9, text: None },
        "Backspace" => KeySpec { key: "Backspace", code: "Backspace", key_code: 8, text: None },
        "Delete" => KeySpec { key: "Delete", code: "Delete", key_code: 46, text: None },
        "Home" => KeySpec { key: "Home", code: "Home", key_code: 36, text: None },
        "End" => KeySpec { key: "End", code: "End", key_code: 35, text: None },
        "PageUp" => KeySpec { key: "PageUp", code: "PageUp", key_code: 33, text: None },
        "PageDown" => KeySpec { key: "PageDown", code: "PageDown", key_code: 34, text: None },
        "ArrowUp" => KeySpec { key: "ArrowUp", code: "ArrowUp", key_code: 38, text: None },
        "ArrowDown" => KeySpec { key: "ArrowDown", code: "ArrowDown", key_code: 40, text: None },
        "ArrowLeft" => KeySpec { key: "ArrowLeft", code: "ArrowLeft", key_code: 37, text: None },
        "ArrowRight" => KeySpec { key: "ArrowRight", code: "ArrowRight", key_code: 39, text: None },
        "Space" => KeySpec { key: " ", code: "Space", key_code: 32, text: Some(" ") },
        _ => return None,
    };
    Some(spec)
}

/// Down/up pair for one key press. `type: keyDown` with `text` also produces
/// the char event, so Enter still submits forms and Space still toggles.
fn key_events(key: &str, modifiers: u32) -> Result<Vec<(&'static str, Value)>, String> {
    let spec = key_spec(key)
        .ok_or_else(|| format!("지원하지 않는 키입니다: {key} (Enter, Escape, Tab, Backspace, Delete, Home, End, PageUp, PageDown, Arrow keys, Space)"))?;
    let mut down = json!({
        "type": "keyDown",
        "key": spec.key,
        "code": spec.code,
        "windowsVirtualKeyCode": spec.key_code,
        "nativeVirtualKeyCode": spec.key_code,
        "modifiers": modifiers,
    });
    if let Some(text) = spec.text {
        down["text"] = json!(text);
        down["unmodifiedText"] = json!(text);
    }
    let mut up = down.clone();
    up["type"] = json!("keyUp");
    if up.get("text").is_some() {
        up.as_object_mut().map(|object| object.remove("text"));
        up.as_object_mut().map(|object| object.remove("unmodifiedText"));
    }
    Ok(vec![("Input.dispatchKeyEvent", down), ("Input.dispatchKeyEvent", up)])
}

/// Ctrl+A then Backspace: clears an input/contenteditable the way a person
/// would, so framework change detection and validation run.
fn clear_events() -> Vec<(&'static str, Value)> {
    let mut events = Vec::new();
    let select_all = json!({
        "type": "keyDown",
        "key": "a",
        "code": "KeyA",
        "windowsVirtualKeyCode": 65,
        "nativeVirtualKeyCode": 65,
        "modifiers": 2,
    });
    let mut select_all_up = select_all.clone();
    select_all_up["type"] = json!("keyUp");
    events.push(("Input.dispatchKeyEvent", select_all));
    events.push(("Input.dispatchKeyEvent", select_all_up));
    let delete = json!({
        "type": "keyDown",
        "key": "Backspace",
        "code": "Backspace",
        "windowsVirtualKeyCode": 8,
        "nativeVirtualKeyCode": 8,
        "modifiers": 0,
    });
    let mut delete_up = delete.clone();
    delete_up["type"] = json!("keyUp");
    events.push(("Input.dispatchKeyEvent", delete));
    events.push(("Input.dispatchKeyEvent", delete_up));
    events
}

async fn click(ws_url: &str, index: u64) -> Result<Value, String> {
    let prepared = evaluate(
        ws_url,
        &element_script(index, CLICK_PREPARE),
    )
    .await?;
    if prepared["ok"] != true {
        let code = prepared["code"].as_str().unwrap_or("failed");
        let message = prepared["error"].as_str().unwrap_or("클릭에 실패했습니다.");
        let mut result = json!({
            "clicked": false,
            "index": index,
            "code": code,
            "error": message,
        });
        if let Some(occluder) = prepared.get("occluder").filter(|value| !value.is_null()) {
            result["occluder"] = occluder.clone();
        }
        return Ok(result);
    }
    let x = prepared["x"].as_f64().ok_or("클릭 좌표를 계산하지 못했습니다.")?;
    let y = prepared["y"].as_f64().ok_or("클릭 좌표를 계산하지 못했습니다.")?;
    let mut via = "pointer";
    let mut warning = Value::Null;
    if let Err(error) = cdp_batch(ws_url, &pointer_click_events(x, y)).await {
        // A socket that dies while the click navigates is expected; anything
        // else is worth retrying through the DOM.
        if error.contains("닫혔") || error.contains("시간 초과") || error.contains("연결") {
            warning = json!(error);
            via = "pointer-unverified";
        } else {
            match evaluate(ws_url, &element_script(index, DOM_CLICK)).await
            {
                Ok(_) => {
                    via = "dom";
                    warning = json!(format!("포인터 이벤트 전송 실패로 DOM 클릭으로 대체했습니다: {error}"));
                }
                Err(fallback) => return Err(format!("포인터 클릭과 DOM 클릭이 모두 실패했습니다: {error} / {fallback}")),
            }
        }
    }
    // Settle the microtask/animation queue so a following observe sees the SPA
    // re-render this click triggered.
    tokio::time::sleep(Duration::from_millis(120)).await;
    let probe = evaluate(
        ws_url,
        &element_script(index, CLICK_PROBE),
    )
    .await;
    let mut received = 0u64;
    let mut field = Value::Null;
    let mut tag = prepared["tag"].clone();
    let mut text = prepared["text"].clone();
    let mut re_rendered = false;
    match probe {
        Ok(value) if value["stale"] == true => {
            // The click landed but the SPA replaced the element (very common
            // for list items): a DOM fallback would hit nothing.
            re_rendered = true;
            warning = json!("클릭 후 요소가 다시 그려졌습니다(페이지가 갱신됨). observe로 현재 화면을 확인하세요.");
        }
        Ok(value) => {
            received = value["received"].as_u64().unwrap_or(0);
            field = value["field"].clone();
            if !value["tag"].is_null() {
                tag = value["tag"].clone();
            }
            if !value["text"].is_null() {
                text = value["text"].clone();
            }
            if value["field"]["connected"] == false {
                re_rendered = true;
            }
        }
        Err(error) => {
            // The click navigated or tore the document down: the action landed,
            // only the follow-up reading is gone.
            warning = json!(format!("클릭 후 페이지를 다시 읽지 못했습니다(이동했을 수 있음): {error}"));
        }
    }
    if received == 0 && via == "pointer" && !re_rendered {
        // The pointer event never reached the element (coordinate drift,
        // sticky overlay): fall back to a DOM click and say so.
        match evaluate(ws_url, &element_script(index, DOM_CLICK)).await
        {
            Ok(_) => {
                via = "dom";
                warning = json!("포인터 클릭이 요소에 도달하지 않아 DOM 클릭으로 대체했습니다.");
            }
            Err(error) => {
                warning = json!(format!("포인터 클릭이 요소에 도달하지 않았고 DOM 클릭도 실패했습니다: {error}"));
            }
        }
    }
    let mut result = json!({
        "clicked": true,
        "index": index,
        "via": via,
        "x": x,
        "y": y,
        "tag": tag,
        "text": text,
        "received": received,
    });
    if let Some(proxy) = prepared["proxy"].as_str().filter(|value| !value.is_empty()) {
        result["proxy"] = json!(proxy);
    }
    if !field.is_null() {
        result["field"] = field;
    }
    if !warning.is_null() {
        result["warning"] = warning;
    }
    Ok(result)
}

async fn type_text(
    ws_url: &str,
    index: u64,
    text: &str,
    clear: bool,
    submit: bool,
    blur: bool,
) -> Result<Value, String> {
    let literal = serde_json::to_string(text).map_err(|error| error.to_string())?;
    let prepared = evaluate(ws_url, &element_script(index, TYPE_PREPARE)).await?;
    if prepared["ok"] != true {
        let code = prepared["code"].as_str().unwrap_or("failed");
        let message = prepared["error"].as_str().unwrap_or("입력 준비에 실패했습니다.");
        let mut result = json!({
            "typed": false,
            "index": index,
            "code": code,
            "error": message,
        });
        if let Some(occluder) = prepared.get("occluder").filter(|value| !value.is_null()) {
            result["occluder"] = occluder.clone();
        }
        return Ok(result);
    }
    // Focus the way a person does — a pointer click — so framework focus
    // handlers (Angular ControlValueAccessor, Lit @focus) run before typing.
    let x = prepared["x"].as_f64().unwrap_or(0.0);
    let y = prepared["y"].as_f64().unwrap_or(0.0);
    let mut warnings: Vec<String> = Vec::new();
    if let Err(error) = cdp_batch(ws_url, &pointer_click_events(x, y)).await {
        warnings.push(format!("포커스용 포인터 클릭 실패: {error}"));
        let _ = evaluate(ws_url, &element_script(index, FOCUS_ONLY)).await;
    }
    if clear {
        if let Err(error) = cdp_batch(ws_url, &clear_events()).await {
            warnings.push(format!("기존 값 지우기 실패: {error}"));
        } else {
            // Ctrl+A is page-visible: confirm the control really emptied before
            // typing, and clear it directly when a page hook swallowed the keys.
            let emptied = evaluate(
                ws_url,
                &element_script(index, "return { ok: true, field: D.field(el) };"),
            )
            .await;
            if let Ok(value) = emptied {
                if value["field"]["length"].as_u64().unwrap_or(0) != 0 {
                    warnings.push("키 입력으로 기존 값을 지우지 못해 직접 비웠습니다.".to_string());
                    let _ = evaluate(
                        ws_url,
                        &element_script(index, "D.setValue(el, ''); return { ok: true };"),
                    )
                    .await;
                }
            }
        }
    } else {
        let _ = evaluate(ws_url, &element_script(index, "return { ok: D.caretToEnd(el) };")).await;
    }
    let mut via = "insertText";
    let mut insert_error = None;
    if let Err(error) = cdp(ws_url, "Input.insertText", json!({ "text": text })).await {
        insert_error = Some(error);
    }
    let mut state = evaluate(ws_url, &element_script(index, TYPE_PROBE)).await?;
    let events = state["events"].as_u64().unwrap_or(0);
    let length = state["field"]["length"].as_u64().unwrap_or(0);
    let has_field = state["field"].is_object();
    if !has_field {
        warnings.push(
            "입력 중 요소가 페이지에서 사라졌습니다(화면이 다시 그려졌을 수 있음). observe로 확인하세요."
                .to_string(),
        );
    }
    let fallback = has_field && (insert_error.is_some() || events == 0 || (length == 0 && !text.is_empty()));
    if fallback {
        // Native insertion did not reach the control (or the caret was not
        // where we thought): set through the prototype setter and fire the
        // input/change events frameworks listen to.
        let body = format!("const field = D.setValue(el, {literal}); return {{ ok: true, field: field }};");
        match evaluate(ws_url, &element_script(index, &body)).await {
            Ok(value) => {
                via = "dom";
                state = value;
                if let Some(error) = insert_error.as_ref() {
                    warnings.push(format!("네이티브 입력 실패로 DOM 입력으로 대체했습니다: {error}"));
                } else {
                    warnings.push("네이티브 입력 이벤트가 감지되지 않아 DOM 입력으로 대체했습니다.".to_string());
                }
            }
            Err(error) => {
                warnings.push(format!("입력값을 반영하지 못했습니다: {error}"));
            }
        }
    }
    if submit {
        if let Err(error) = cdp_batch(ws_url, &key_events("Enter", 0)?).await {
            warnings.push(format!("Enter 전송 실패: {error}"));
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    if blur {
        if let Err(error) = evaluate(ws_url, &element_script(index, "return { ok: D.blur(el) };")).await {
            warnings.push(format!("blur 실패: {error}"));
        }
    }
    if state["field"]["connected"] == false {
        warnings.push(
            "입력 후 요소가 페이지에서 사라졌습니다(화면이 다시 그려졌을 수 있음). observe로 확인하세요."
                .to_string(),
        );
    }
    let field = state["field"].clone();
    let mut result = json!({
        "typed": true,
        "index": index,
        "via": via,
        "events": events,
        "submit": submit,
        "blurred": blur,
        "field": field,
    });
    if !warnings.is_empty() {
        result["warnings"] = json!(warnings);
    }
    Ok(result)
}

async fn press(ws_url: &str, key: &str, modifiers: u32) -> Result<Value, String> {
    let events = key_events(key, modifiers)?;
    cdp_batch(ws_url, &events).await?;
    Ok(json!({
        "pressed": key,
        "modifiers": modifier_names(modifiers),
    }))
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
            // `clear` keeps the original replace-the-value behaviour; SPAs that
            // append (search boxes) can pass false to keep the caret position.
            let clear = args["clear"].as_bool().unwrap_or(true);
            let submit = args["submit"].as_bool().unwrap_or(false);
            let blur = args["blur"].as_bool().unwrap_or(false);
            type_text(ws_url, element_index(args)?, text, clear, submit, blur).await
        }
        "press" => {
            let key = args["key"].as_str().ok_or("key 인자가 필요합니다.")?;
            press(ws_url, key, modifier_bits(args)).await
        }
        "screenshot" => screenshot(ws_url, workspace).await,
        other => Err(format!(
            "지원하지 않는 브라우저 동작입니다: {other} (status, open, observe, click, type, press, screenshot, close)"
        )),
    }
}

/// Opens a visible persistent-profile browser window for the owner to log in,
/// sign up or finish 2FA. The caller waits for `resolve_login_handoff`; after
/// completion the same browser session stays attached for browser_control.
pub async fn start_login_handoff(
    data_dir: &Path,
    owner_id: &str,
    raw_url: &str,
    reason: &str,
) -> Result<(Value, tokio::sync::oneshot::Receiver<bool>), String> {
    let (url, host) = login_target(raw_url)?;
    let reason: String = reason.trim().chars().take(300).collect();
    let id = uuid::Uuid::new_v4().to_string();
    let (sender, receiver) = tokio::sync::oneshot::channel();
    register_pending_login(
        id.clone(), url.clone(), host.clone(), reason.clone(), owner_id.to_string(), sender,
    )?;
    let result = async {
        let _action_guard = BROWSER_ACTION_LOCK.lock().await;
        let port = ensure_session_mode(data_dir, false, true).await?;
        let target = page_target(port, owner_id).await?;
        let ws_url = target["webSocketDebuggerUrl"]
            .as_str()
            .ok_or("브라우저 페이지 WebSocket 주소가 없습니다.")?;
        navigate(ws_url, &url).await
    }
    .await;
    match result {
        Ok(_) => Ok((json!({
            "id": id,
            "url": url,
            "host": host,
            "reason": reason,
            "visible": true,
        }), receiver)),
        Err(error) => {
            clear_login_if(&id);
            Err(error)
        }
    }
}

pub fn cancel_login_handoff(id: &str) {
    clear_login_if(id);
}

/// Fills a saved login secret into the current page. The resolver receives the
/// real page URL so it can reject host mismatches before decryption; the
/// secret is only embedded in the CDP evaluation and never returned in the
/// result, logs or tool output. The submit button is always a separate action.
pub async fn fill_secret_for_owner<F>(
    expected_site: &str,
    selector: &str,
    data_dir: &Path,
    owner_id: &str,
    resolve: F,
) -> Result<Value, String>
where
    F: FnOnce(&str) -> Result<String, String> + Send,
{
    let selector = selector.trim();
    if selector.is_empty()
        || selector.chars().count() > 500
        || selector.chars().any(|character| character.is_control())
    {
        return Err("selector 인자가 필요하며 500자 이내여야 합니다.".into());
    }
    let _action_guard = BROWSER_ACTION_LOCK.lock().await;
    let port = ensure_session(data_dir, false).await?;
    let target = page_target(port, owner_id).await?;
    let ws_url = target["webSocketDebuggerUrl"]
        .as_str()
        .ok_or("브라우저 페이지 WebSocket 주소가 없습니다.")?;
    let current_url = evaluate(ws_url, "location.href")
        .await?
        .as_str()
        .unwrap_or("")
        .to_string();
    let secret = resolve(&current_url)?;
    if secret.is_empty() {
        return Err("저장된 비밀 정보가 비어 있습니다.".into());
    }
    let selector_json = serde_json::to_string(selector).map_err(|error| error.to_string())?;
    let value_json = serde_json::to_string(&secret).map_err(|error| error.to_string())?;
    let body = format!(
        "let el; try {{ el = document.querySelector({selector_json}); }} catch (error) {{ return {{ ok: false, error: '선택자를 해석하지 못했습니다.' }}; }}\n\
         if (!el) return {{ ok: false, error: '선택자에 맞는 입력창을 찾지 못했습니다.' }};\n\
         const tag = el.tagName ? el.tagName.toLowerCase() : '';\n\
         if (tag !== 'input') return {{ ok: false, error: '비밀 정보는 input 입력창에만 넣을 수 있습니다.' }};\n\
         if (!D.editable(el)) return {{ ok: false, error: '입력할 수 없는 입력창입니다.' }};\n\
         try {{ el.setAttribute('data-dominion-secret', '1'); }} catch (error) {{}}\n\
         D.setValue(el, {value_json});\n\
         return {{ ok: true, tag: tag }};"
    );
    let result = evaluate(ws_url, &wrap_script(&body)).await?;
    if result["ok"] != true {
        return Err(result["error"]
            .as_str()
            .unwrap_or("비밀 정보를 입력하지 못했습니다.")
            .to_string());
    }
    Ok(json!({
        "filled": true,
        "site": expected_site,
        "selector": selector,
        "tag": result["tag"],
        "note": "값을 입력했습니다. 제출 버튼은 별도로 눌러야 합니다.",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_handoff_validates_urls_and_resolves_exactly_once() {
        assert_eq!(login_target("https://Example.com/login").unwrap().1, "example.com");
        assert!(login_target("javascript:alert(1)").is_err());
        assert!(login_target("file:///etc/passwd").is_err());
        assert!(login_target("not a url").is_err());
        let (sender, receiver) = tokio::sync::oneshot::channel();
        register_pending_login("login-test-1".into(), "https://example.com/login".into(),
            "example.com".into(), "테스트".into(), "owner".into(), sender).unwrap();
        assert_eq!(pending_login().unwrap()["host"], "example.com");
        assert!(resolve_login_handoff("wrong-id", true).is_err());
        assert_eq!(resolve_login_handoff("login-test-1", true).unwrap()["completed"], true);
        assert_eq!(receiver.blocking_recv(), Ok(true));
        assert!(pending_login().is_none());
        assert!(resolve_login_handoff("login-test-1", false).is_err(), "resolved request cannot be replayed");
    }

    #[test]
    fn element_script_resolves_the_observed_index() {
        let script = element_script(3, "return { ok: true };");
        assert!(script.contains("D.get(3)"), "{script}");
        assert!(script.contains("return { ok: true };"), "{script}");
        // A stale index must be reported, never silently re-pointed at
        // whatever element carries the attribute after a re-render.
        assert!(script.contains("stale: true"), "{script}");
        assert!(script.contains("__dominion"), "helper scope is installed");
    }

    #[test]
    fn click_helper_hit_tests_before_dispatching() {
        // A cookie banner or modal over the target must surface as a clear
        // occluded/disabled result instead of a silent no-op click.
        for needle in [
            "elementFromPoint",
            "scrollIntoViewIfNeeded",
            "aria-disabled",
            "code: 'occluded'",
            "code: 'offscreen'",
            "shadowRoot",
        ] {
            assert!(DOMINION_JS.contains(needle), "missing {needle}");
        }
    }

    #[test]
    fn fill_secret_masks_filled_one_time_code_and_password_inputs() {
        for needle in ["data-dominion-secret", "one-time-code", "current-password", "totp"] {
            assert!(DOMINION_JS.contains(needle), "missing {needle}");
        }
        // Filling marks the element and returns only a tag, never its value.
        let source = include_str!("browser.rs");
        assert!(source.contains("data-dominion-secret"));
    }

    #[test]
    fn typing_helper_uses_native_input_events() {
        // Angular/React/Lit only enable their save button when a real input
        // event arrives, so the fallback must set through the prototype setter
        // and dispatch input/change rather than assigning `.value` alone.
        for needle in [
            "HTMLInputElement.prototype",
            "HTMLTextAreaElement.prototype",
            "new W.InputEvent('input'",
            "dispatchEvent(new W.Event('change'",
            "isContentEditable",
            "setSelectionRange",
        ] {
            assert!(DOMINION_JS.contains(needle), "missing {needle}");
        }
    }

    #[test]
    fn snapshot_script_reports_dialogs_focus_and_truncation() {
        for needle in [
            "role=dialog",
            "role=alertdialog",
            "aria-modal=true",
            "dialogs:",
            "focused:",
            "truncated:",
            "shadowRoots:",
            "disabled: D.disabled(el)",
            "readonly:",
            "inDialog:",
        ] {
            assert!(SNAPSHOT_SCRIPT.contains(needle), "missing {needle}");
        }
    }

    #[test]
    fn pointer_click_events_are_one_ordered_left_click() {
        let events = pointer_click_events(120.5, 240.25);
        assert_eq!(events.len(), 3);
        let kinds: Vec<&str> = events
            .iter()
            .map(|(method, params)| {
                assert_eq!(*method, "Input.dispatchMouseEvent");
                params["type"].as_str().unwrap()
            })
            .collect();
        assert_eq!(kinds, vec!["mouseMoved", "mousePressed", "mouseReleased"]);
        for (_, params) in &events {
            assert_eq!(params["x"], json!(120.5));
            assert_eq!(params["y"], json!(240.25));
            assert_eq!(params["pointerType"], json!("mouse"));
        }
        assert_eq!(events[1].1["button"], json!("left"));
        assert_eq!(events[1].1["buttons"], json!(1));
        assert_eq!(events[1].1["clickCount"], json!(1));
        assert_eq!(events[2].1["buttons"], json!(0));
    }

    #[test]
    fn key_events_carry_text_for_enter_and_space() {
        let enter = key_events("Enter", 0).unwrap();
        assert_eq!(enter.len(), 2);
        assert_eq!(enter[0].1["type"], json!("keyDown"));
        assert_eq!(enter[0].1["text"], json!("\r"));
        assert_eq!(enter[0].1["code"], json!("Enter"));
        assert_eq!(enter[1].1["type"], json!("keyUp"));
        assert!(enter[1].1.get("text").is_none());
        let space = key_events("Space", 0).unwrap();
        assert_eq!(space[0].1["text"], json!(" "));
        let tab = key_events("Tab", 0).unwrap();
        assert_eq!(tab[0].1["windowsVirtualKeyCode"], json!(9));
        assert!(key_events("Tab", 10).unwrap()[0].1["modifiers"] == json!(10));
        assert!(key_events("F13", 0).is_err());
    }

    #[test]
    fn clear_events_select_all_then_delete() {
        let events = clear_events();
        assert_eq!(events.len(), 4);
        assert_eq!(events[0].1["key"], json!("a"));
        assert_eq!(events[0].1["modifiers"], json!(2));
        assert_eq!(events[1].1["type"], json!("keyUp"));
        assert_eq!(events[2].1["key"], json!("Backspace"));
        assert_eq!(events[3].1["type"], json!("keyUp"));
    }

    #[test]
    fn modifier_bits_reads_the_tool_argument() {
        assert_eq!(modifier_bits(&json!({})), 0);
        assert_eq!(modifier_bits(&json!({"modifiers": ["ctrl", "shift"]})), 10);
        assert_eq!(modifier_bits(&json!({"modifiers": ["cmd"]})), 4);
        assert_eq!(modifier_bits(&json!({"modifiers": ["nope"]})), 0);
        assert_eq!(modifier_names(10), vec!["ctrl", "shift"]);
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
        // A small stand-in for an SPA form: the save button only enables once a
        // real input event arrives, and one button is covered by an overlay.
        let html = r#"<html><head><title>Start</title></head><body>
<h1>Hello</h1>
<button id="press" onclick="document.title='Clicked'">Press me</button>
<input id="n" aria-label="Name" oninput="document.getElementById('echo').textContent=this.value;document.getElementById('save').disabled=this.value.length===0">
<button id="save" disabled>Save</button>
<div id="echo"></div>
<div style="position:relative;width:200px;height:40px;margin-top:8px">
  <button id="covered">Covered</button>
  <div style="position:absolute;left:0;top:0;right:0;bottom:0;background:#fff"></div>
</div>
</body></html>"#;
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
        let clicked = execute("click", &json!({ "index": index }), &dir, &dir)
            .await
            .unwrap();
        assert_eq!(clicked["clicked"], json!(true));
        assert_eq!(clicked["via"], json!("pointer"), "{clicked}");
        assert!(clicked["received"].as_u64().unwrap_or(0) >= 1, "{clicked}");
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
        let typed = execute(
            "type",
            &json!({ "index": input, "text": "dominion" }),
            &dir,
            &dir,
        )
        .await
        .unwrap();
        assert_eq!(typed["typed"], json!(true), "{typed}");
        assert_eq!(typed["via"], json!("insertText"), "{typed}");
        assert!(typed["events"].as_u64().unwrap_or(0) >= 1, "{typed}");
        assert_eq!(typed["field"]["value"], json!("dominion"), "{typed}");
        let typed_state = execute("observe", &json!({}), &dir, &dir).await.unwrap();
        let elements = typed_state["elements"].as_array().unwrap();
        assert!(elements
            .iter()
            .any(|element| element["text"] == "dominion"));
        // The framework-style listener fired: the mirror text updated and the
        // save button left its disabled state.
        assert!(typed_state["text"]
            .as_str()
            .unwrap_or("")
            .contains("dominion"));
        let save = elements
            .iter()
            .find(|element| element["text"] == "Save")
            .expect("save button");
        assert_eq!(save["disabled"], json!(false), "{typed_state}");
        // An element under an overlay is refused with the blocker named, rather
        // than producing a silent no-op click.
        let covered = elements
            .iter()
            .find(|element| element["text"] == "Covered")
            .expect("covered button")["index"]
            .as_u64()
            .unwrap();
        let blocked = execute("click", &json!({ "index": covered }), &dir, &dir)
            .await
            .unwrap();
        assert_eq!(blocked["clicked"], json!(false), "{blocked}");
        assert_eq!(blocked["code"], json!("occluded"), "{blocked}");
        assert!(blocked["occluder"]["tag"].as_str().is_some(), "{blocked}");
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
        assert!(SNAPSHOT_SCRIPT.contains("querySelectorAll"));
        assert!(DOMINION_JS.contains("data-dominion-idx"));
        assert!(SNAPSHOT_SCRIPT.contains("elements.push"));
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
