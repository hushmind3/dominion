//! Desktop control layer — the computer manipulation contract.
//!
//! This module is the boundary between the tool surface (`computer`) and
//! platform input/capture backends. Following the replaceable-module
//! principle: callers depend only on [`DesktopPort`], the backend is chosen
//! at exactly one assembly point ([`backend`]), and adding a platform means
//! implementing the trait, not rewriting call sites.
//!
//! Ladder order: ref/label actions run on OS accessibility first
//! (step 3, re-resolved immediately before acting); only on failure
//! *with* caller-supplied coordinates does the raw coordinate
//! backend (step 5) run, demotion reported, never hidden. Mutating
//! actions additionally pass the per-app consent gate ([`consent`]):
//! only user-approved apps may be manipulated.
//!
//! Design record: docs/DESKTOP-CONTROL-2026-12-12.md

pub mod accessibility;
pub mod args;
pub mod consent;
pub mod mcp_server;

use accessibility::AccessibilityPort;
pub use args::{validate, Args};
use dominion_accessibility::ElementAction;
use serde_json::{json, Value};
use std::sync::Arc;

/// One observed screen frame, ready for the model.
pub struct Screenshot {
    pub width: u32,
    pub height: u32,
    /// `data:image/png;base64,…` — the same shape attachments use.
    pub data_url: String,
}

/// Mouse button names accepted by the tool schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

impl Button {
    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "left" | "" | "l" => Ok(Self::Left),
            "right" | "r" => Ok(Self::Right),
            "middle" | "m" => Ok(Self::Middle),
            other => Err(format!("알 수 없는 버튼: {other}")),
        }
    }
}

/// The contract every backend implements. Errors are plain Korean strings,
/// matching the existing tool convention. Coordinates are physical pixels on
/// the primary monitor; backends must reject out-of-range input rather than
/// silently clamp it (the tool layer validates first, the backend is the last
/// line of defence).
pub trait DesktopPort: Send + Sync {
    fn name(&self) -> &'static str;

    /// Actions this backend can faithfully execute. The tool description is
    /// generated from this list so an unsupported platform advertises nothing.
    fn capabilities(&self) -> Vec<&'static str>;

    fn screen_size(&self) -> Result<(u32, u32), String>;

    fn screenshot(&self) -> Result<Screenshot, String>;

    fn click(&self, x: u32, y: u32, button: Button) -> Result<(), String>;

    fn double_click(&self, x: u32, y: u32, button: Button) -> Result<(), String>;

    fn move_mouse(&self, x: u32, y: u32) -> Result<(), String>;

    fn type_text(&self, text: &str) -> Result<(), String>;

    /// `key` names a single key; `modifiers` are held down around it.
    fn press_key(&self, key: &str, modifiers: &[String]) -> Result<(), String>;

    /// Vertical scroll in notch units; negative scrolls up.
    fn scroll(&self, delta: i32) -> Result<(), String>;
}

/// The single assembly point: Windows (SendInput/GDI), Linux
/// (X11/XTest); other platforms get an honest refusal.
pub fn backend() -> Result<Arc<dyn DesktopPort>, String> {
    #[cfg(target_os = "windows")]
    {
        Ok(Arc::new(crate::addons::desktop::windows::WindowsDesktop::new()?))
    }
    #[cfg(target_os = "linux")]
    { Ok(Arc::new(crate::addons::desktop::linux::LinuxDesktop::new()?)) }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        Err("데스크톱 제어는 현재 Windows와 Linux(X11)만 지원합니다.".to_string())
    }
}

// ------------------------------------------------------------------ tool

/// Execute one action: accessibility first for ref/label-addressed
/// actions, coordinate backend as the reported demotion fallback.
/// All platform calls block (D-Bus, AX, UIA, input injection), so the
/// whole action runs on a blocking thread.
pub async fn execute(action: &str, args: &Value) -> Result<Value, String> {
    let action = action.to_string();
    let args = args.clone();
    tokio::task::spawn_blocking(move || {
        execute_blocking(
            &action,
            &args,
            &backend,
            &AccessibilityPort::shared(),
            consent::ConsentStore::shared(),
        )
    })
    .await
    .map_err(|_| "데스크톱 작업이 중단되었습니다.".to_string())?
}

/// Synchronous core with both ports injected, so the
/// accessibility-first / demote-on-failure routing is testable with
/// scripted backends and no real desktop.
pub fn execute_blocking(
    action: &str,
    args: &Value,
    coordinate: &dyn Fn() -> Result<Arc<dyn DesktopPort>, String>,
    accessibility: &AccessibilityPort,
    consent_store: &consent::ConsentStore,
) -> Result<Value, String> {
    let validated = validate(action, args)?;
    match validated.action.as_str() {
        "consent_status" => return Ok(consent_store.status()),
        "consent_decide" | "consent_revoke" => {
            return consent::handle_consent_action(consent_store, &validated.action, args)
        }
        _ => {}
    }
    if matches!(
        validated.action.as_str(),
        "click" | "double_click" | "move" | "type" | "key" | "scroll"
    ) {
        let ref_app = validated
            .element_ref
            .as_deref()
            .and_then(|reference| accessibility.app_for_ref(reference));
        consent::guard_action(
            consent_store,
            &validated.action,
            validated.app.as_deref(),
            ref_app,
        )?;
    }
    match validated.action.as_str() {
        "status" => Ok(status(coordinate, accessibility, consent_store)),
        "snapshot" => accessibility.snapshot(validated.app.as_deref()),
        "click" if validated.element_ref.is_some() || validated.label.is_some() => {
            match accessibility.act(
                validated.element_ref.as_deref(),
                validated.label.as_deref(),
                &ElementAction::Press,
            ) {
                Ok(result) => Ok(result),
                // Demote only to coordinates the caller actually
                // supplied; without them the accessibility error is
                // the honest answer, never a guessed click.
                Err(error) if validated.has_coords => {
                    let mut result = coordinate_click(coordinate, &validated, false)?;
                    mark_demoted(&mut result, &error);
                    Ok(result)
                }
                Err(error) => Err(error),
            }
        }
        "type" if validated.element_ref.is_some() || validated.label.is_some() => {
            match accessibility.act(
                validated.element_ref.as_deref(),
                validated.label.as_deref(),
                &ElementAction::SetValue(validated.text.clone()),
            ) {
                Ok(mut result) => {
                    result["chars"] = json!(validated.text.chars().count());
                    Ok(result)
                }
                Err(error) if validated.has_coords => {
                    let mut result = coordinate_type(coordinate, &validated).map_err(
                        |fallback_error| {
                            format!(
                                "접근성 경로 실패({error}); 좌표 경로 강등도 실패했습니다: {fallback_error}"
                            )
                        },
                    )?;
                    mark_demoted(&mut result, &error);
                    Ok(result)
                }
                Err(error) => Err(error),
            } }
        "screenshot" => {
            let port = coordinate()?;
            let shot = port.screenshot()?;
            Ok(json!({
                "width": shot.width,
                "height": shot.height,
                "dataUrl": shot.data_url,
            }))
        }
        "click" => coordinate_click(coordinate, &validated, false),
        "double_click" => coordinate_click(coordinate, &validated, true),
        "move" => {
            let port = coordinate()?;
            check_bounds(&port, &validated)?;
            port.move_mouse(validated.x, validated.y)?;
            Ok(json!({"ok": true, "via": "coordinates", "x": validated.x, "y": validated.y}))
        }
        "type" => coordinate_type(coordinate, &validated),
        "key" => {
            let port = coordinate()?;
            port.press_key(&validated.key, &validated.modifiers)?;
            Ok(json!({"ok": true, "via": "coordinates", "key": validated.key}))
        }
        "scroll" => {
            let port = coordinate()?;
            port.scroll(validated.delta)?;
            Ok(json!({"ok": true, "via": "coordinates", "delta": validated.delta}))
        }
        other => Err(format!("알 수 없는 동작: {other}")),
    }
}

/// Both surfaces reported honestly: a missing coordinate backend
/// (macOS/Linux today) or a missing accessibility bus is a field,
/// not a failed status call.
fn status(
    coordinate: &dyn Fn() -> Result<Arc<dyn DesktopPort>, String>,
    accessibility: &AccessibilityPort,
    consent_store: &consent::ConsentStore,
) -> Value {
    let (backend_name, capabilities, screen, coordinate_error) = match coordinate() {
        Ok(port) => {
            let screen = port
                .screen_size()
                .map(|(width, height)| json!({"width": width, "height": height}))
                .unwrap_or(Value::Null);
            (
                json!(port.name()),
                json!(port.capabilities()),
                screen,
                Value::Null,
            )
        }
        Err(error) => (Value::Null, json!([]), Value::Null, json!(error)),
    };
    json!({
        "backend": backend_name,
        "capabilities": capabilities,
        "screen": screen,
        "coordinateError": coordinate_error,
        "accessibility": accessibility.status(),
        "consent": consent_store.status(),
    })
}

/// Screen size bounds every coordinate action before it reaches the
/// input subsystem: the agent can never click outside the monitor
/// area it was shown, which is the "모니터 밖으로 안 나옴" boundary.
fn check_bounds(port: &Arc<dyn DesktopPort>, validated: &Args) -> Result<(), String> {
    let (width, height) = port.screen_size()?;
    if validated.x >= width || validated.y >= height {
        return Err(format!(
            "좌표 ({}, {})가 화면 범위({}x{}) 밖입니다.",
            validated.x, validated.y, width, height
        ));
    }
    Ok(())
}

fn coordinate_click(
    coordinate: &dyn Fn() -> Result<Arc<dyn DesktopPort>, String>,
    validated: &Args,
    double: bool,
) -> Result<Value, String> {
    let port = coordinate()?;
    check_bounds(&port, validated)?;
    if double {
        port.double_click(validated.x, validated.y, validated.button)?;
    } else {
        port.click(validated.x, validated.y, validated.button)?;
    }
    Ok(json!({
        "ok": true,
        "via": "coordinates",
        "ladderStep": "screenshot_zoom",
        "x": validated.x,
        "y": validated.y,
        "button": format!("{:?}", validated.button).to_lowercase(),
    }))
}

fn coordinate_type(
    coordinate: &dyn Fn() -> Result<Arc<dyn DesktopPort>, String>,
    validated: &Args,
) -> Result<Value, String> {
    let port = coordinate()?;
    port.type_text(&validated.text)?;
    Ok(json!({
        "ok": true,
        "via": "coordinates",
        "ladderStep": "screenshot_zoom",
        "chars": validated.text.chars().count(),
    }))
}

/// A demoted result says so, with the accessibility failure that
/// caused it — the ladder accounting reads `ladderStep`, the model
/// reads why its ref did not work.
fn mark_demoted(result: &mut Value, accessibility_error: &str) {
    result["demotedFrom"] = json!("os_accessibility");
    result["accessibilityError"] = json!(accessibility_error);
}

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(target_os = "windows")]
pub mod capture;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_rejects_missing_coordinates_and_unknown_actions() {
        assert!(validate("click", &json!({})).is_err());
        assert!(validate("click", &json!({"x": -1, "y": 0})).is_err());
        assert!(validate("type", &json!({})).is_err());
        assert!(validate("key", &json!({"key": ""})).is_err());
        assert!(validate("nonsense", &json!({})).is_err());
        let ok = validate("click", &json!({"x": 100, "y": 200})).unwrap();
        assert_eq!(ok.x, 100);
        assert_eq!(ok.y, 200);
        assert_eq!(ok.button, Button::Left);
        let right = validate("click", &json!({"x": 1, "y": 1, "button": "right"})).unwrap();
        assert_eq!(right.button, Button::Right);
        assert!(validate("click", &json!({"x": 1, "y": 1, "button": "up"})).is_err());
    }

    #[test]
    fn modifiers_and_delta_default_safely() {
        let ok = validate("key", &json!({"key": "Return"})).unwrap();
        assert!(ok.modifiers.is_empty());
        assert_eq!(ok.delta, 1);
        let scrolled = validate("scroll", &json!({"delta": -3})).unwrap();
        assert_eq!(scrolled.delta, -3);
    }

    #[test]
    fn button_parse_covers_aliases() {
        assert_eq!(Button::parse("").unwrap(), Button::Left);
        assert_eq!(Button::parse("middle").unwrap(), Button::Middle);
        assert!(Button::parse("nope").is_err());
    }

    #[test]
    fn validate_accepts_ref_addressed_click_and_rejects_half_coordinates() {
        let by_ref = validate("click", &json!({"ref": "g1:e0"})).unwrap();
        assert_eq!(by_ref.element_ref.as_deref(), Some("g1:e0"));
        assert!(!by_ref.has_coords);
        assert!(validate("click", &json!({"x": 10})).is_err());
        assert!(validate("snapshot", &json!({"app": "메모"})).is_ok());
    }

    // ---- accessibility-first routing over scripted backends ----

    use dominion_accessibility::{
        A11yError, AccessibilityBackend, ElementNode, PermissionStatus, Role,
    };
    use std::sync::Mutex;

    #[derive(Clone, Default)]
    struct FakeA11y {
        tree: Arc<Mutex<Vec<ElementNode>>>,
        performed: Arc<Mutex<Vec<(String, ElementAction)>>>,
    }

    impl AccessibilityBackend for FakeA11y {
        fn name(&self) -> &'static str {
            "fake-a11y"
        }
        fn permission(&mut self) -> PermissionStatus {
            PermissionStatus::Granted
        }
        fn tree(
            &mut self,
            _app_filter: Option<&str>,
        ) -> dominion_accessibility::Result<Vec<ElementNode>> {
            Ok(self.tree.lock().unwrap().clone())
        }
        fn perform(
            &mut self,
            native_id: &str,
            action: &ElementAction,
        ) -> dominion_accessibility::Result<()> {
            if native_id == "broken" {
                return Err(A11yError::Backend("플랫폼 호출 실패".into()));
            }
            self.performed
                .lock()
                .unwrap()
                .push((native_id.to_string(), action.clone()));
            Ok(())
        }
    }

    fn fake_tree() -> Vec<ElementNode> {
        let mut root = ElementNode::leaf("app", Role::Application, "메모");
        root.app = "메모".into();
        let mut save = ElementNode::leaf("save", Role::Button, "저장");
        save.app = "메모".into();
        let mut title = ElementNode::leaf("title", Role::TextField, "제목");
        title.app = "메모".into();
        root.children = vec![save, title];
        vec![root]
    }

    #[derive(Default)]
    struct FakeCoordinate {
        clicks: Mutex<Vec<(u32, u32)>>,
        typed: Mutex<Vec<String>>,
    }

    impl DesktopPort for FakeCoordinate {
        fn name(&self) -> &'static str {
            "fake-coordinate"
        }
        fn capabilities(&self) -> Vec<&'static str> {
            vec!["click", "type"]
        }
        fn screen_size(&self) -> Result<(u32, u32), String> {
            Ok((1920, 1080))
        }
        fn screenshot(&self) -> Result<Screenshot, String> {
            Err("없음".into())
        }
        fn click(&self, x: u32, y: u32, _button: Button) -> Result<(), String> {
            self.clicks.lock().unwrap().push((x, y));
            Ok(())
        }
        fn double_click(&self, x: u32, y: u32, button: Button) -> Result<(), String> {
            self.click(x, y, button)
        }
        fn move_mouse(&self, _x: u32, _y: u32) -> Result<(), String> {
            Ok(())
        }
        fn type_text(&self, text: &str) -> Result<(), String> {
            self.typed.lock().unwrap().push(text.to_string());
            Ok(())
        }
        fn press_key(&self, _key: &str, _modifiers: &[String]) -> Result<(), String> {
            Ok(())
        }
        fn scroll(&self, _delta: i32) -> Result<(), String> {
            Ok(())
        }
    }

    fn ports(
        tree: Vec<ElementNode>,
    ) -> (
        FakeA11y,
        Arc<FakeCoordinate>,
        AccessibilityPort,
        consent::ConsentStore,
    ) {
        let a11y = FakeA11y {
            tree: Arc::new(Mutex::new(tree)),
            performed: Arc::default(),
        };
        let handle = a11y.clone();
        let port = AccessibilityPort::new(Box::new(move || {
            Ok(Box::new(handle.clone())
                as Box<dyn AccessibilityBackend + Send>)
        }));
        let store = consent::ConsentStore::new(
            std::env::temp_dir().join(format!("dominion-desktop-test-{}.json", std::process::id())),
        );
        store
            .decide("메모", consent::Decision::Allow, false)
            .unwrap();
        (a11y, Arc::new(FakeCoordinate::default()), port, store)
    }

    #[test]
    fn snapshot_then_click_by_ref_uses_accessibility_not_coordinates() {
        let (a11y, coordinate, port, store) = ports(fake_tree());
        let factory = {
            let coordinate = Arc::clone(&coordinate);
            move || Ok(Arc::clone(&coordinate) as Arc<dyn DesktopPort>)
        };
        let snapshot = execute_blocking("snapshot", &json!({}), &factory, &port, &store).unwrap();
        assert_eq!(snapshot["via"], "accessibility");
        assert_eq!(snapshot["elements"].as_array().unwrap().len(), 2);
        let reference = snapshot["elements"][0]["ref"].as_str().unwrap().to_string();
        assert_eq!(reference, "g1:e0");

        let clicked =
            execute_blocking("click", &json!({"ref": reference}), &factory, &port, &store).unwrap();
        assert_eq!(clicked["via"], "accessibility");
        assert_eq!(clicked["ladderStep"], "os_accessibility");
        assert_eq!(
            a11y.performed.lock().unwrap().as_slice(),
            &[("save".to_string(), ElementAction::Press)]
        );
        assert!(coordinate.clicks.lock().unwrap().is_empty());
    }

    #[test]
    fn click_by_label_grounds_against_a_fresh_snapshot() {
        let (a11y, coordinate, port, store) = ports(fake_tree());
        let factory = {
            let coordinate = Arc::clone(&coordinate);
            move || Ok(Arc::clone(&coordinate) as Arc<dyn DesktopPort>)
        };
        let clicked =
            execute_blocking("click", &json!({"label": "저장 버튼", "app": "메모"}), &factory, &port, &store).unwrap();
        assert_eq!(clicked["via"], "accessibility");
        assert_eq!(a11y.performed.lock().unwrap().len(), 1);
        assert!(coordinate.clicks.lock().unwrap().is_empty());
    }

    #[test]
    fn accessibility_failure_demotes_to_supplied_coordinates() {
        let (a11y, coordinate, port, store) = ports(fake_tree());
        let factory = {
            let coordinate = Arc::clone(&coordinate);
            move || Ok(Arc::clone(&coordinate) as Arc<dyn DesktopPort>)
        };
        let snapshot = execute_blocking("snapshot", &json!({}), &factory, &port, &store).unwrap();
        let reference = snapshot["elements"][0]["ref"].as_str().unwrap().to_string();
        // Element vanishes before the click: re-resolution refuses,
        // the supplied coordinates are the demotion fallback.
        *a11y.tree.lock().unwrap() = vec![];
        let clicked = execute_blocking(
            "click",
            &json!({"ref": reference, "x": 50, "y": 35}),
            &factory,
            &port,
            &store,
        )
        .unwrap();
        assert_eq!(clicked["via"], "coordinates");
        assert_eq!(clicked["ladderStep"], "screenshot_zoom");
        assert_eq!(clicked["demotedFrom"], "os_accessibility");
        assert!(clicked["accessibilityError"]
            .as_str()
            .unwrap()
            .contains("사라졌습니다"));
        assert_eq!(coordinate.clicks.lock().unwrap().as_slice(), &[(50, 35)]);
        assert!(a11y.performed.lock().unwrap().is_empty());
    }

    #[test]
    fn accessibility_failure_without_coordinates_is_an_error_not_a_guess() {
        let (a11y, coordinate, port, store) = ports(fake_tree());
        let factory = {
            let coordinate = Arc::clone(&coordinate);
            move || Ok(Arc::clone(&coordinate) as Arc<dyn DesktopPort>)
        };
        let snapshot = execute_blocking("snapshot", &json!({}), &factory, &port, &store).unwrap();
        let reference = snapshot["elements"][0]["ref"].as_str().unwrap().to_string();
        *a11y.tree.lock().unwrap() = vec![];
        let error =
            execute_blocking("click", &json!({"ref": reference}), &factory, &port, &store).unwrap_err();
        assert!(error.contains("사라졌습니다"), "{error}");
        assert!(coordinate.clicks.lock().unwrap().is_empty());
    }

    #[test]
    fn type_by_ref_sets_value_and_failure_demotes_to_coordinate_typing() {
        let (a11y, coordinate, port, store) = ports(fake_tree());
        let factory = {
            let coordinate = Arc::clone(&coordinate);
            move || Ok(Arc::clone(&coordinate) as Arc<dyn DesktopPort>)
        };
        let snapshot = execute_blocking("snapshot", &json!({}), &factory, &port, &store).unwrap();
        let title_ref = snapshot["elements"][1]["ref"].as_str().unwrap().to_string();
        let typed = execute_blocking(
            "type",
            &json!({"ref": title_ref, "text": "새 제목"}),
            &factory,
            &port,
            &store,
        )
        .unwrap();
        assert_eq!(typed["via"], "accessibility");
        assert_eq!(
            a11y.performed.lock().unwrap().as_slice(),
            &[(
                "title".to_string(),
                ElementAction::SetValue("새 제목".into())
            )]
        );
        assert!(coordinate.typed.lock().unwrap().is_empty());

        // Unknown label without coordinates: refuse, never type blind
        // into whatever happens to be focused.
        let refused = execute_blocking(
            "type", &json!({"label": "없는 입력", "text": "본문", "app": "메모"}), &factory, &port, &store);
        assert!(refused.is_err());
        assert!(coordinate.typed.lock().unwrap().is_empty());
    }

    #[test]
    fn status_reports_accessibility_when_coordinate_backend_is_absent() {
        let (_a11y, _coordinate, port, store) = ports(fake_tree());
        let factory = || Err("데스크톱 제어는 현재 Windows만 지원합니다.".to_string());
        let status = execute_blocking("status", &json!({}), &factory, &port, &store).unwrap();
        assert!(status["backend"].is_null());
        assert!(status["coordinateError"].as_str().is_some());
        assert_eq!(status["accessibility"]["backend"], "fake-a11y");
        assert_eq!(status["accessibility"]["permission"], "granted");
    }
    #[test]
    fn consent_gate_blocks_unapproved_app_and_decide_unblocks_it() {
        let (_a11y, coordinate, port, store) = ports(fake_tree());
        let factory = {
            let coordinate = Arc::clone(&coordinate);
            move || Ok(Arc::clone(&coordinate) as Arc<dyn DesktopPort>)
        };
        // Coordinate click naming an unapproved app: refused, no click.
        let blocked = execute_blocking(
            "click",
            &json!({"x": 10, "y": 10, "app": "브라우저"}),
            &factory,
            &port,
            &store,
        )
        .unwrap_err();
        assert!(blocked.contains("CONSENT_REQUIRED"), "{blocked}");
        assert!(coordinate.clicks.lock().unwrap().is_empty());
        // Anonymous coordinate click: refused too.
        assert!(execute_blocking(
            "click",
            &json!({"x": 10, "y": 10}),
            &factory,
            &port,
            &store
        )
        .is_err());
        // Record the user's decision, then the same click runs.
        let decided = execute_blocking(
            "consent_decide",
            &json!({"app": "브라우저", "decision": "allow", "remember": false}),
            &factory,
            &port,
            &store,
        )
        .unwrap();
        assert_eq!(decided["decision"], "allow");
        assert_eq!(decided["remembered"], false);
        execute_blocking(
            "click",
            &json!({"x": 10, "y": 10, "app": "브라우저"}),
            &factory,
            &port,
            &store,
        )
        .unwrap();
        assert_eq!(coordinate.clicks.lock().unwrap().as_slice(), &[(10, 10)]);
        let status = execute_blocking("consent_status", &json!({}), &factory, &port, &store)
            .unwrap();
        assert_eq!(status["enforcement"], "enforce");
    }
}
