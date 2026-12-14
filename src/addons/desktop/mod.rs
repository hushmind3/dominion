//! Desktop control layer — the computer manipulation contract.
//!
//! This module is the boundary between the tool surface (`computer`) and
//! platform input/capture backends. Following the replaceable-module
//! principle: callers depend only on [`DesktopPort`], the backend is chosen
//! at exactly one assembly point ([`backend`]), and adding a platform means
//! implementing the trait, not rewriting call sites.
//!
//! Execution order follows the ladder: an action addressed by snapshot
//! ref or label runs on the OS accessibility backend first
//! ([`accessibility`], step 3, snapshot + ref grounding with
//! re-resolution immediately before acting); only when that fails *and*
//! the caller also supplied the coordinate fallback does the raw
//! coordinate backend (step 5) run, with the demotion reported in the
//! result instead of hidden.
//!
//! Design record: docs/DESKTOP-CONTROL-2026-12-12.md

pub mod accessibility;

use accessibility::AccessibilityPort;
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

/// Validate one `computer` action's arguments. Returning the validated tuple
/// here keeps the backend adapters free of schema concerns.
pub fn validate(action: &str, args: &Value) -> Result<Args, String> {
    let element_ref = args["ref"]
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let label = args["label"]
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let has_coords = match (args["x"].as_i64(), args["y"].as_i64()) {
        (Some(x), Some(y)) => {
            if x < 0 || y < 0 {
                return Err("좌표는 음수가 될 수 없습니다.".into());
            }
            true
        }
        (None, None) => false,
        _ => return Err("x와 y 좌표는 함께 필요합니다.".into()),
    };
    match action {
        "status" | "screenshot" | "scroll" | "snapshot" => {}
        // A click is addressed by accessibility ref/label first; raw
        // coordinates alone, or as the demotion fallback, also work.
        "click" => {
            if !has_coords && element_ref.is_none() && label.is_none() {
                return Err(
                    "click에는 snapshot의 ref, 요소 label, 또는 x/y 좌표 중 하나가 필요합니다."
                        .into(),
                );
            }
        }
        "double_click" | "move" => {
            if !has_coords {
                return Err("x/y 좌표가 필요합니다.".into());
            }
        }
        "type" => {
            args["text"]
                .as_str()
                .filter(|text| !text.is_empty())
                .ok_or("text 인자가 필요합니다.")?;
        }
        "key" => {
            args["key"]
                .as_str()
                .filter(|key| !key.is_empty())
                .ok_or("key 인자가 필요합니다.")?;
        }
        other => return Err(format!("알 수 없는 동작: {other}")),
    }
    Ok(Args {
        action: action.to_string(),
        x: args["x"].as_i64().unwrap_or(0) as u32,
        y: args["y"].as_i64().unwrap_or(0) as u32,
        has_coords,
        button: Button::parse(args["button"].as_str().unwrap_or("left"))?,
        text: args["text"].as_str().unwrap_or("").to_string(),
        key: args["key"].as_str().unwrap_or("").to_string(),
        modifiers: args["modifiers"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        delta: args["delta"].as_i64().unwrap_or(1) as i32,
        element_ref,
        label,
        app: args["app"]
            .as_str()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string),
    })
}

/// Validated action arguments, produced by [`validate`].
pub struct Args {
    pub action: String,
    pub x: u32,
    pub y: u32,
    /// Whether x/y were actually supplied (the demotion fallback),
    /// as opposed to defaulting to 0.
    pub has_coords: bool,
    pub button: Button,
    pub text: String,
    pub key: String,
    pub modifiers: Vec<String>,
    pub delta: i32,
    /// Snapshot element ref (`g<generation>:e<index>`) addressing the
    /// accessibility path.
    pub element_ref: Option<String>,
    /// Element label to ground against a fresh snapshot when no ref
    /// was supplied.
    pub label: Option<String>,
    /// Application name filter for `snapshot`.
    pub app: Option<String>,
}

/// Execute one action: accessibility first for ref/label-addressed
/// actions, coordinate backend as the reported demotion fallback.
/// All platform calls block (D-Bus, AX, UIA, input injection), so the
/// whole action runs on a blocking thread.
pub async fn execute(action: &str, args: &Value) -> Result<Value, String> {
    let action = action.to_string();
    let args = args.clone();
    tokio::task::spawn_blocking(move || {
        execute_blocking(&action, &args, &backend, &AccessibilityPort::shared())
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
) -> Result<Value, String> {
    let validated = validate(action, args)?;
    match validated.action.as_str() {
        "status" => Ok(status(coordinate, accessibility)),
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
    ) -> (FakeA11y, Arc<FakeCoordinate>, AccessibilityPort) {
        let a11y = FakeA11y {
            tree: Arc::new(Mutex::new(tree)),
            performed: Arc::default(),
        };
        let handle = a11y.clone();
        let port = AccessibilityPort::new(Box::new(move || {
            Ok(Box::new(handle.clone())
                as Box<dyn AccessibilityBackend + Send>)
        }));
        (a11y, Arc::new(FakeCoordinate::default()), port)
    }

    #[test]
    fn snapshot_then_click_by_ref_uses_accessibility_not_coordinates() {
        let (a11y, coordinate, port) = ports(fake_tree());
        let factory = {
            let coordinate = Arc::clone(&coordinate);
            move || Ok(Arc::clone(&coordinate) as Arc<dyn DesktopPort>)
        };
        let snapshot = execute_blocking("snapshot", &json!({}), &factory, &port).unwrap();
        assert_eq!(snapshot["via"], "accessibility");
        assert_eq!(snapshot["elements"].as_array().unwrap().len(), 2);
        let reference = snapshot["elements"][0]["ref"].as_str().unwrap().to_string();
        assert_eq!(reference, "g1:e0");

        let clicked =
            execute_blocking("click", &json!({"ref": reference}), &factory, &port).unwrap();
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
        let (a11y, coordinate, port) = ports(fake_tree());
        let factory = {
            let coordinate = Arc::clone(&coordinate);
            move || Ok(Arc::clone(&coordinate) as Arc<dyn DesktopPort>)
        };
        let clicked =
            execute_blocking("click", &json!({"label": "저장 버튼"}), &factory, &port).unwrap();
        assert_eq!(clicked["via"], "accessibility");
        assert_eq!(a11y.performed.lock().unwrap().len(), 1);
        assert!(coordinate.clicks.lock().unwrap().is_empty());
    }

    #[test]
    fn accessibility_failure_demotes_to_supplied_coordinates() {
        let (a11y, coordinate, port) = ports(fake_tree());
        let factory = {
            let coordinate = Arc::clone(&coordinate);
            move || Ok(Arc::clone(&coordinate) as Arc<dyn DesktopPort>)
        };
        let snapshot = execute_blocking("snapshot", &json!({}), &factory, &port).unwrap();
        let reference = snapshot["elements"][0]["ref"].as_str().unwrap().to_string();
        // Element vanishes before the click: re-resolution refuses,
        // the supplied coordinates are the demotion fallback.
        *a11y.tree.lock().unwrap() = vec![];
        let clicked = execute_blocking(
            "click",
            &json!({"ref": reference, "x": 50, "y": 35}),
            &factory,
            &port,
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
        let (a11y, coordinate, port) = ports(fake_tree());
        let factory = {
            let coordinate = Arc::clone(&coordinate);
            move || Ok(Arc::clone(&coordinate) as Arc<dyn DesktopPort>)
        };
        let snapshot = execute_blocking("snapshot", &json!({}), &factory, &port).unwrap();
        let reference = snapshot["elements"][0]["ref"].as_str().unwrap().to_string();
        *a11y.tree.lock().unwrap() = vec![];
        let error =
            execute_blocking("click", &json!({"ref": reference}), &factory, &port).unwrap_err();
        assert!(error.contains("사라졌습니다"), "{error}");
        assert!(coordinate.clicks.lock().unwrap().is_empty());
    }

    #[test]
    fn type_by_ref_sets_value_and_failure_demotes_to_coordinate_typing() {
        let (a11y, coordinate, port) = ports(fake_tree());
        let factory = {
            let coordinate = Arc::clone(&coordinate);
            move || Ok(Arc::clone(&coordinate) as Arc<dyn DesktopPort>)
        };
        let snapshot = execute_blocking("snapshot", &json!({}), &factory, &port).unwrap();
        let title_ref = snapshot["elements"][1]["ref"].as_str().unwrap().to_string();
        let typed = execute_blocking(
            "type",
            &json!({"ref": title_ref, "text": "새 제목"}),
            &factory,
            &port,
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
            "type", &json!({"label": "없는 입력", "text": "본문"}), &factory, &port);
        assert!(refused.is_err());
        assert!(coordinate.typed.lock().unwrap().is_empty());
    }

    #[test]
    fn status_reports_accessibility_when_coordinate_backend_is_absent() {
        let (_a11y, _coordinate, port) = ports(fake_tree());
        let factory = || Err("데스크톱 제어는 현재 Windows만 지원합니다.".to_string());
        let status = execute_blocking("status", &json!({}), &factory, &port).unwrap();
        assert!(status["backend"].is_null());
        assert!(status["coordinateError"].as_str().is_some());
        assert_eq!(status["accessibility"]["backend"], "fake-a11y");
        assert_eq!(status["accessibility"]["permission"], "granted");
    }
}
