//! Desktop control layer — the computer manipulation contract.
//!
//! This module is the boundary between the tool surface (`computer`) and
//! platform input/capture backends. Following the replaceable-module
//! principle: callers depend only on [`DesktopPort`], the backend is chosen
//! at exactly one assembly point ([`backend`]), and adding a platform means
//! implementing the trait, not rewriting call sites.
//!
//! Design record: docs/DESKTOP-CONTROL-2026-12-12.md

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

/// The single assembly point. Windows and macOS are implemented; other
/// platforms return an honest refusal instead of a fake success.
pub fn backend() -> Result<Arc<dyn DesktopPort>, String> {
    #[cfg(target_os = "windows")]
    {
        Ok(Arc::new(crate::addons::desktop::windows::WindowsDesktop::new()?))
    }
    #[cfg(target_os = "macos")]
    {
        Ok(Arc::new(crate::addons::desktop::macos::MacDesktop::new()?))
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Err("데스크톱 제어는 현재 Windows와 macOS에서 지원합니다.".to_string())
    }
}

// ------------------------------------------------------------------ tool

/// Validate one `computer` action's arguments. Returning the validated tuple
/// here keeps the backend adapters free of schema concerns.
pub fn validate(action: &str, args: &Value) -> Result<Args, String> {
    match action {
        "status" | "screenshot" | "scroll" => {}
        "click" | "double_click" | "move" => {
            let x = args["x"].as_i64().ok_or("x 좌표가 필요합니다.")?;
            let y = args["y"].as_i64().ok_or("y 좌표가 필요합니다.")?;
            if x < 0 || y < 0 {
                return Err("좌표는 음수가 될 수 없습니다.".into());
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
    })
}

/// Validated action arguments, produced by [`validate`].
pub struct Args {
    pub action: String,
    pub x: u32,
    pub y: u32,
    pub button: Button,
    pub text: String,
    pub key: String,
    pub modifiers: Vec<String>,
    pub delta: i32,
}

/// Execute one validated action against the assembled backend.
pub async fn execute(action: &str, args: &Value) -> Result<Value, String> {
    let validated = validate(action, args)?;
    let port = backend()?;
    // Screen size bounds every coordinate action before it reaches the input
    // subsystem: the agent can never click outside the monitor area it was
    // shown, which is the "모니터 밖으로 안 나옴" boundary.
    let (width, height) = port.screen_size()?;
    let in_bounds = |x: u32, y: u32| x < width && y < height;
    let backend = Arc::clone(&port);
    match validated.action.as_str() {
        "status" => Ok(json!({
            "backend": backend.name(),
            "capabilities": backend.capabilities(),
            "screen": {"width": width, "height": height},
        })),
        "screenshot" => {
            let shot = tokio::task::spawn_blocking(move || backend.screenshot())
                .await
                .map_err(|_| "스크린샷 작업이 중단되었습니다.")??;
            Ok(json!({
                "width": shot.width,
                "height": shot.height,
                "dataUrl": shot.data_url,
            }))
        }
        "click" | "double_click" => {
            if !in_bounds(validated.x, validated.y) {
                return Err(format!(
                    "좌표 ({}, {})가 화면 범위({}x{}) 밖입니다.",
                    validated.x, validated.y, width, height
                ));
            }
            let x = validated.x;
            let y = validated.y;
            let button = validated.button;
            let double = validated.action == "double_click";
            tokio::task::spawn_blocking(move || {
                if double {
                    backend.double_click(x, y, button)
                } else {
                    backend.click(x, y, button)
                }
            })
            .await
            .map_err(|_| "클릭 작업이 중단되었습니다.")??;
            Ok(json!({"ok": true, "x": x, "y": y, "button": format!("{button:?}").to_lowercase()}))
        }
        "move" => {
            if !in_bounds(validated.x, validated.y) {
                return Err(format!(
                    "좌표 ({}, {})가 화면 범위({}x{}) 밖입니다.",
                    validated.x, validated.y, width, height
                ));
            }
            let x = validated.x;
            let y = validated.y;
            tokio::task::spawn_blocking(move || backend.move_mouse(x, y))
                .await
                .map_err(|_| "마우스 이동 작업이 중단되었습니다.")??;
            Ok(json!({"ok": true, "x": x, "y": y}))
        }
        "type" => {
            let text = validated.text.clone();
            let chars = text.chars().count();
            tokio::task::spawn_blocking(move || backend.type_text(&text))
                .await
                .map_err(|_| "타이핑 작업이 중단되었습니다.")??;
            Ok(json!({"ok": true, "chars": chars}))
        }
        "key" => {
            let key = validated.key.clone();
            let modifiers = validated.modifiers.clone();
            let echoed = key.clone();
            tokio::task::spawn_blocking(move || backend.press_key(&key, &modifiers))
                .await
                .map_err(|_| "키 작업이 중단되었습니다.")??;
            Ok(json!({"ok": true, "key": echoed}))
        }
        "scroll" => {
            let delta = validated.delta;
            tokio::task::spawn_blocking(move || backend.scroll(delta))
                .await
                .map_err(|_| "스크롤 작업이 중단되었습니다.")??;
            Ok(json!({"ok": true, "delta": delta}))
        }
        other => Err(format!("알 수 없는 동작: {other}")),
    }
}

#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(target_os = "windows")]
pub mod capture;
#[cfg(target_os = "macos")]
pub mod macos;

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

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn macos_backend_executes_status_without_side_effects() {
        let status = execute("status", &json!({})).await.expect("status");
        assert_eq!(status["backend"], "macos-enigo");
        let width = status["screen"]["width"].as_u64().unwrap();
        let height = status["screen"]["height"].as_u64().unwrap();
        assert!(width >= 640 && height >= 480);
    }
}
