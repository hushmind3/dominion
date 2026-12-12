//! Windows desktop backend — enigo input plus GDI capture.
//!
//! enigo's Windows path sends `KEYEVENTF_UNICODE` for text (Korean and other
//! non-ASCII included) and `SetCursorPos`/`SendInput` for the mouse, so the
//! adapter stays a thin mapping layer over the [`DesktopPort`] contract.
//! Enigo instances are created per blocking call because the type carries
//! held-key state and is not `Sync`; construction is cheap on Windows.

use super::{Button, DesktopPort, Screenshot};
use enigo::{Axis, Button as EnigoButton, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings};

/// Tool-facing key name → enigo [`Key`]. Unknown names are refused rather
/// than guessed; the tool schema lists the supported vocabulary.
fn map_key(name: &str) -> Result<Key, String> {
    Ok(match name.to_lowercase().as_str() {
        "enter" | "return" => Key::Return,
        "escape" | "esc" => Key::Escape,
        "tab" => Key::Tab,
        "up" | "arrowup" => Key::UpArrow,
        "down" | "arrowdown" => Key::DownArrow,
        "left" | "arrowleft" => Key::LeftArrow,
        "right" | "arrowright" => Key::RightArrow,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "insert" | "ins" => Key::Insert,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" | "pgup" => Key::PageUp,
        "pagedown" | "pgdn" => Key::PageDown,
        "space" => Key::Space,
        "capslock" => Key::CapsLock,
        "numlock" => Key::Numlock,
        "printscreen" | "prtsc" => Key::PrintScr,
        "volumeup" => Key::VolumeUp,
        "volumemute" => Key::VolumeMute,
        "playpause" => Key::MediaPlayPause,
        "a" => Key::A,
        "b" => Key::B,
        "c" => Key::C,
        "d" => Key::D,
        "e" => Key::E,
        "f" => Key::F,
        "g" => Key::G,
        "h" => Key::H,
        "i" => Key::I,
        "j" => Key::J,
        "k" => Key::K,
        "l" => Key::L,
        "m" => Key::M,
        "n" => Key::N,
        "o" => Key::O,
        "p" => Key::P,
        "q" => Key::Q,
        "r" => Key::R,
        "s" => Key::S,
        "t" => Key::T,
        "u" => Key::U,
        "v" => Key::V,
        "w" => Key::W,
        "x" => Key::X,
        "y" => Key::Y,
        "z" => Key::Z,
        "0" => Key::Num0,
        "1" => Key::Num1,
        "2" => Key::Num2,
        "3" => Key::Num3,
        "4" => Key::Num4,
        "5" => Key::Num5,
        "6" => Key::Num6,
        "7" => Key::Num7,
        "8" => Key::Num8,
        "9" => Key::Num9,
        other => {
            if let Some(rest) = other.strip_prefix('f') {
                if let Ok(number) = rest.parse::<u8>() {
                    return match number {
                        1 => Ok(Key::F1),
                        2 => Ok(Key::F2),
                        3 => Ok(Key::F3),
                        4 => Ok(Key::F4),
                        5 => Ok(Key::F5),
                        6 => Ok(Key::F6),
                        7 => Ok(Key::F7),
                        8 => Ok(Key::F8),
                        9 => Ok(Key::F9),
                        10 => Ok(Key::F10),
                        11 => Ok(Key::F11),
                        12 => Ok(Key::F12),
                        13 => Ok(Key::F13),
                        14 => Ok(Key::F14),
                        15 => Ok(Key::F15),
                        16 => Ok(Key::F16),
                        17 => Ok(Key::F17),
                        18 => Ok(Key::F18),
                        19 => Ok(Key::F19),
                        20 => Ok(Key::F20),
                        _ => return Err(format!("지원하지 않는 키: {other}")),
                    };
                }
            }
            return Err(format!("지원하지 않는 키: {other}"));
        }
    })
}

fn map_modifier(name: &str) -> Result<Key, String> {
    match name.to_lowercase().as_str() {
        "ctrl" | "control" => Ok(Key::LControl),
        "alt" | "menu" => Ok(Key::LMenu),
        "shift" => Ok(Key::LShift),
        "win" | "super" => Ok(Key::LWin),
        other => Err(format!("지원하지 않는 수식자: {other}")),
    }
}

fn map_button(button: Button) -> EnigoButton {
    match button {
        Button::Left => EnigoButton::Left,
        Button::Right => EnigoButton::Right,
        Button::Middle => EnigoButton::Middle,
    }
}

fn enigo() -> Result<Enigo, String> {
    Enigo::new(&Settings::default())
        .map_err(|error| format!("키보드/마우스 장치 연결 실패: {error}"))
}

/// The only Windows implementation of the desktop contract today.
pub struct WindowsDesktop;

impl WindowsDesktop {
    pub fn new() -> Result<Self, String> {
        // Fail fast when the input subsystem is unavailable (service session,
        // locked workstation) instead of on the first click.
        let _probe = enigo()?;
        Ok(Self)
    }
}

impl Default for WindowsDesktop {
    fn default() -> Self {
        Self
    }
}

impl DesktopPort for WindowsDesktop {
    fn name(&self) -> &'static str {
        "windows-sendinput"
    }

    fn capabilities(&self) -> Vec<&'static str> {
        vec![
            "screenshot",
            "click",
            "double_click",
            "move",
            "type",
            "key",
            "scroll",
        ]
    }

    fn screen_size(&self) -> Result<(u32, u32), String> {
        let (width, height, _, _) = super::capture::virtual_desktop();
        Ok((width, height))
    }

    fn screenshot(&self) -> Result<Screenshot, String> {
        let (width, height, data_url) = super::capture::capture_png_data_url()?;
        Ok(Screenshot {
            width,
            height,
            data_url,
        })
    }

    fn click(&self, x: u32, y: u32, button: Button) -> Result<(), String> {
        let mut input = enigo()?;
        input
            .move_mouse(x as i32, y as i32, Coordinate::Abs)
            .map_err(|error| format!("마우스 이동 실패: {error}"))?;
        let enigo_button = map_button(button);
        input
            .button(enigo_button, Direction::Press)
            .map_err(|error| format!("버튼 누름 실패: {error}"))?;
        input
            .button(enigo_button, Direction::Release)
            .map_err(|error| format!("버튼 해제 실패: {error}"))
    }

    fn double_click(&self, x: u32, y: u32, button: Button) -> Result<(), String> {
        self.click(x, y, button)?;
        // A short gap reads as a double click to every application without
        // risking a triple click; 60ms is below the OS double-click threshold
        // on stock settings but above SendInput coalescing.
        std::thread::sleep(std::time::Duration::from_millis(60));
        self.click(x, y, button)
    }

    fn move_mouse(&self, x: u32, y: u32) -> Result<(), String> {
        enigo()?
            .move_mouse(x as i32, y as i32, Coordinate::Abs)
            .map_err(|error| format!("마우스 이동 실패: {error}"))
    }

    fn type_text(&self, text: &str) -> Result<(), String> {
        enigo()?
            .text(text)
            .map_err(|error| format!("타이핑 실패: {error}"))
    }

    fn press_key(&self, key: &str, modifiers: &[String]) -> Result<(), String> {
        let mut input = enigo()?;
        let mut held = Vec::new();
        for modifier in modifiers {
            let key = map_modifier(modifier)?;
            input
                .key(key, Direction::Press)
                .map_err(|error| format!("수식자 누름 실패: {error}"))?;
            held.push(key);
        }
        let key = map_key(key)?;
        let result = input.key(key, Direction::Click);
        for held_key in held.iter().rev() {
            let _ = input.key(*held_key, Direction::Release);
        }
        result.map_err(|error| format!("키 입력 실패: {error}"))
    }

    fn scroll(&self, delta: i32) -> Result<(), String> {
        enigo()?
            .scroll(delta, Axis::Vertical)
            .map_err(|error| format!("스크롤 실패: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn key_names_cover_the_common_vocabulary() {
        assert!(matches!(map_key("Enter").unwrap(), Key::Return));
        assert!(matches!(map_key("escape").unwrap(), Key::Escape));
        assert!(matches!(map_key("ArrowUp").unwrap(), Key::UpArrow));
        assert!(matches!(map_key("f12").unwrap(), Key::F12));
        assert!(map_key("f36").is_err());
        assert!(map_key("q77").is_err());
        assert!(map_key("").is_err());
    }

    #[test]
    fn modifier_names_are_recognised() {
        assert!(matches!(map_modifier("ctrl").unwrap(), Key::LControl));
        assert!(matches!(map_modifier("Shift").unwrap(), Key::LShift));
        assert!(map_modifier("fn").is_err());
    }

    #[test]
    fn backend_advertises_only_what_it_implements() {
        let port: Arc<dyn DesktopPort> = Arc::new(WindowsDesktop);
        assert_eq!(port.name(), "windows-sendinput");
        for capability in ["screenshot", "click", "type", "key", "scroll"] {
            assert!(port.capabilities().contains(&capability));
        }
    }
}
