//! `computer` action argument validation — schema concerns live
//! here so the backend adapters and the routing core stay free of
//! them. Split out of `mod.rs` (ratchet freeze) with no behaviour
//! change.

use super::Button;
use serde_json::Value;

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
        "status" | "screenshot" | "scroll" | "snapshot" | "consent_status"
        | "consent_decide" | "consent_revoke" => {}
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

