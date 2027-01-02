//! macOS desktop backend — enigo input plus CoreGraphics capture.
//!
//! Both halves reuse permissively licensed crates already in the lockfile
//! instead of local FFI bindings: `enigo` (MIT, the same input crate the
//! Windows backend uses) posts mouse/keyboard events, and `core-graphics`
//! (MIT/Apache-2.0, an enigo macOS dependency) captures the primary display.
//!
//! Permissions: input needs Accessibility (enigo checks and opens the system
//! prompt); screenshots need Screen Recording. The contract's coordinates and
//! screenshots are in display pixels; CoreGraphics pointer events take
//! display points, so inputs are scaled by the primary display's backing
//! ratio (Retina aware).

use super::{Button, DesktopPort, Screenshot};
use core_graphics::access::ScreenCaptureAccess;
use core_graphics::base::kCGImageAlphaPremultipliedLast;
use core_graphics::color_space::CGColorSpace;
use core_graphics::context::CGContext;
use core_graphics::display::CGDisplay;
use core_graphics::geometry::{CGPoint, CGRect, CGSize};
use enigo::{
    Axis, Button as EnigoButton, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings,
};

/// Tool-facing key name → enigo [`Key`]. Mirrors the Windows vocabulary.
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
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" | "pgup" => Key::PageUp,
        "pagedown" | "pgdn" => Key::PageDown,
        "space" => Key::Space,
        "capslock" => Key::CapsLock,
        "volumeup" => Key::VolumeUp,
        "volumedown" => Key::VolumeDown,
        "volumemute" => Key::VolumeMute,
        "playpause" => Key::MediaPlayPause,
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
            // macOS enigo exposes letters/digits through layout-aware Unicode
            // keys (Key::A.. only exist on Windows).
            let mut chars = other.chars();
            if let (Some(ch), None) = (chars.next(), chars.next()) {
                if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
                    return Ok(Key::Unicode(ch));
                }
            }
            return Err(format!("지원하지 않는 키: {other}"));
        }
    })
}

fn map_modifier(name: &str) -> Result<Key, String> {
    match name.to_lowercase().as_str() {
        "ctrl" | "control" => Ok(Key::Control),
        "alt" | "option" | "opt" => Ok(Key::Option),
        "shift" => Ok(Key::Shift),
        "cmd" | "command" | "meta" | "win" | "super" => Ok(Key::Meta),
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
    match Enigo::new(&Settings::default()) {
        Ok(input) => Ok(input),
        Err(enigo::NewConError::NoPermission) => Err(
            "손쉬운 사용(Accessibility) 권한이 필요합니다. 시스템 설정 → 개인정보 보호 및 보안 → 손쉬운 사용에서 DOMINION(또는 실행 중인 터미널/엔진)을 켠 뒤 다시 시도하세요."
                .to_string(),
        ),
        Err(error) => Err(format!("키보드/마우스 장치 연결 실패: {error}")),
    }
}

/// Primary display size in physical pixels plus its size in points.
fn display_geometry() -> Result<(u32, u32, f64, f64), String> {
    let display = CGDisplay::main();
    let pixels_w = display.pixels_wide();
    let pixels_h = display.pixels_high();
    let bounds = display.bounds();
    if pixels_w == 0
        || pixels_h == 0
        || bounds.size.width <= 0.0
        || bounds.size.height <= 0.0
    {
        return Err("화면 크기를 확인하지 못했습니다.".into());
    }
    Ok((
        pixels_w as u32,
        pixels_h as u32,
        bounds.size.width,
        bounds.size.height,
    ))
}

/// Display pixels (screenshot coordinates) → CoreGraphics points.
fn to_points(x: u32, y: u32) -> Result<(i32, i32), String> {
    let (pixels_w, pixels_h, points_w, points_h) = display_geometry()?;
    let point_x = (x as f64 * points_w / pixels_w as f64).round() as i32;
    let point_y = (y as f64 * points_h / pixels_h as f64).round() as i32;
    Ok((point_x, point_y))
}

struct VecWriter(Vec<u8>);

impl std::io::Write for VecWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Capture the primary display and return a PNG data URL.
fn capture_png_data_url() -> Result<(u32, u32, String), String> {
    let access = ScreenCaptureAccess;
    if !access.preflight() {
        let _ = access.request();
        return Err(
            "화면 기록 권한이 필요합니다. 시스템 설정 → 개인정보 보호 및 보안 → 화면 기록에서 DOMINION(또는 실행 중인 터미널/엔진)을 켠 뒤 다시 시도하세요."
                .to_string(),
        );
    }
    let display = CGDisplay::main();
    let image = display
        .image()
        .ok_or_else(|| "화면을 캡처하지 못했습니다. 화면 기록 권한을 확인하세요.".to_string())?;
    let width = image.width();
    let height = image.height();
    if width == 0 || height == 0 {
        return Err("화면 캡처 크기를 확인하지 못했습니다.".into());
    }
    let color_space = CGColorSpace::create_device_rgb();
    // RGBA, 8 bits per channel, premultiplied alpha: the byte order the png
    // crate expects, independent of the display image's native layout.
    let mut context = CGContext::create_bitmap_context(
        None,
        width,
        height,
        8,
        0,
        &color_space,
        kCGImageAlphaPremultipliedLast,
    );
    let rect = CGRect::new(
        &CGPoint::new(0.0, 0.0),
        &CGSize::new(width as f64, height as f64),
    );
    context.draw_image(rect, &image);
    let stride = context.bytes_per_row();
    let raw = context.data();
    let packed;
    let pixels: &[u8] = if stride == width * 4 {
        raw
    } else {
        let mut buffer = Vec::with_capacity(width * height * 4);
        for row in raw.chunks(stride) {
            buffer.extend_from_slice(&row[..width * 4]);
        }
        packed = buffer;
        &packed
    };
    let mut collector = VecWriter(Vec::new());
    let mut encoder = png::Encoder::new(&mut collector, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|error| format!("PNG 인코더를 만들 수 없습니다: {error}"))?;
    writer
        .write_image_data(pixels)
        .map_err(|error| format!("PNG 인코딩 실패: {error}"))?;
    writer
        .finish()
        .map_err(|_| "PNG 기록 마무리 실패".to_string())?;
    use base64::Engine as _;
    let data_url = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&collector.0)
    );
    Ok((width as u32, height as u32, data_url))
}

/// macOS implementation of the desktop contract.
pub struct MacDesktop;

impl MacDesktop {
    pub fn new() -> Result<Self, String> {
        Ok(Self)
    }
}

impl Default for MacDesktop {
    fn default() -> Self {
        Self
    }
}

impl DesktopPort for MacDesktop {
    fn name(&self) -> &'static str {
        "macos-enigo"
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
        let (width, height, _, _) = display_geometry()?;
        Ok((width, height))
    }

    fn screenshot(&self) -> Result<Screenshot, String> {
        let (width, height, data_url) = capture_png_data_url()?;
        Ok(Screenshot {
            width,
            height,
            data_url,
        })
    }

    fn click(&self, x: u32, y: u32, button: Button) -> Result<(), String> {
        let (point_x, point_y) = to_points(x, y)?;
        let mut input = enigo()?;
        input
            .move_mouse(point_x, point_y, Coordinate::Abs)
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
        std::thread::sleep(std::time::Duration::from_millis(60));
        self.click(x, y, button)
    }

    fn move_mouse(&self, x: u32, y: u32) -> Result<(), String> {
        let (point_x, point_y) = to_points(x, y)?;
        enigo()?
            .move_mouse(point_x, point_y, Coordinate::Abs)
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
            let modifier_key = map_modifier(modifier)?;
            input
                .key(modifier_key, Direction::Press)
                .map_err(|error| format!("수식자 누름 실패: {error}"))?;
            held.push(modifier_key);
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
        assert!(matches!(map_modifier("ctrl").unwrap(), Key::Control));
        assert!(matches!(map_modifier("Shift").unwrap(), Key::Shift));
        assert!(matches!(map_modifier("cmd").unwrap(), Key::Meta));
        assert!(matches!(map_modifier("option").unwrap(), Key::Option));
        assert!(map_modifier("hyper").is_err());
    }

    #[test]
    fn backend_advertises_only_what_it_implements() {
        let port: Arc<dyn DesktopPort> = Arc::new(MacDesktop);
        assert_eq!(port.name(), "macos-enigo");
        for capability in ["screenshot", "click", "type", "key", "scroll"] {
            assert!(port.capabilities().contains(&capability));
        }
    }

    #[test]
    fn screen_size_reports_positive_physical_pixels() {
        let port = MacDesktop::new().unwrap();
        let (width, height) = port.screen_size().unwrap();
        assert!(width >= 640 && height >= 480, "{width}x{height}");
        let (point_x, point_y) = to_points(width - 1, height - 1).unwrap();
        assert!(point_x >= 0 && point_y >= 0);
    }

    #[test]
    fn capture_produces_a_valid_png_when_permitted() {
        if !ScreenCaptureAccess.preflight() {
            // Permission is per-host; the refusing error is covered by the
            // explicit preflight message path, so skip on hosts without it.
            return;
        }
        let (width, height, data_url) = capture_png_data_url().expect("스크린샷 실패");
        assert!(width >= 640 && height >= 480);
        let encoded = data_url
            .strip_prefix("data:image/png;base64,")
            .expect("data url prefix");
        let bytes = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            encoded,
        )
        .expect("base64 디코딩 실패");
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    }
}
