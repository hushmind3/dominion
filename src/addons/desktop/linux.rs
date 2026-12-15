//! Linux desktop backend — X11 capture and XTest input.
//!
//! The transport lives in `dominion_accessibility::x11` (shared with
//! the accessibility window-tree fallback, so there is one XTest
//! implementation); this adapter maps the [`DesktopPort`] contract
//! onto it and encodes captures to the PNG data-URL shape the model
//! already receives on Windows.
//!
//! A fresh connection is opened per call: it reads `DISPLAY` at call
//! time (a session that gains a display later works without restart),
//! carries no held-key state between calls, and keeps the port
//! `Send + Sync` without a lock. Connection setup on a local X server
//! is sub-millisecond; the screenshot encode dominates anyway.

use super::{Button, DesktopPort, Screenshot};
use dominion_accessibility::x11::X11;

pub struct LinuxDesktop;

impl LinuxDesktop {
    /// Fail fast when there is no usable display instead of on the
    /// first click. The probe connection is dropped; calls reconnect.
    pub fn new() -> Result<Self, String> {
        let _probe = X11::connect_from_env()?;
        Ok(Self)
    }

    fn connect(&self) -> Result<X11, String> {
        X11::connect_from_env()
    }
}

fn x_button(button: Button) -> u8 {
    match button {
        Button::Left => 1,
        Button::Middle => 2,
        Button::Right => 3,
    }
}

/// RGBA8 → `data:image/png;base64,…`, same shape as the Windows GDI
/// capture path.
fn png_data_url(width: u32, height: u32, rgba: &[u8]) -> Result<String, String> {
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
    let mut collector = VecWriter(Vec::new());
    let mut encoder = png::Encoder::new(&mut collector, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|error| format!("PNG 인코더를 만들 수 없습니다: {error}"))?;
    writer
        .write_image_data(rgba)
        .map_err(|error| format!("PNG 인코딩 실패: {error}"))?;
    writer
        .finish()
        .map_err(|error| format!("PNG 기록 마무리 실패: {error}"))?;
    use base64::Engine;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(collector.0)
    ))
}

impl DesktopPort for LinuxDesktop {
    fn name(&self) -> &'static str {
        "linux-x11-xtest"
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
        Ok(self.connect()?.screen_size())
    }

    fn screenshot(&self) -> Result<Screenshot, String> {
        let (width, height, rgba) = self.connect()?.capture_rgba()?;
        Ok(Screenshot {
            width,
            height,
            data_url: png_data_url(width, height, &rgba)?,
        })
    }

    fn click(&self, x: u32, y: u32, button: Button) -> Result<(), String> {
        self.connect()?.click(x, y, x_button(button))
    }

    fn double_click(&self, x: u32, y: u32, button: Button) -> Result<(), String> {
        self.connect()?.double_click(x, y, x_button(button))
    }

    fn move_mouse(&self, x: u32, y: u32) -> Result<(), String> {
        self.connect()?.move_mouse(x, y)
    }

    fn type_text(&self, text: &str) -> Result<(), String> {
        self.connect()?.type_text(text)
    }

    fn press_key(&self, key: &str, modifiers: &[String]) -> Result<(), String> {
        self.connect()?.press_key(key, modifiers)
    }

    fn scroll(&self, delta: i32) -> Result<(), String> {
        self.connect()?.scroll(delta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn backend_advertises_only_what_it_implements() {
        let port: std::sync::Arc<dyn DesktopPort> = std::sync::Arc::new(LinuxDesktop);
        assert_eq!(port.name(), "linux-x11-xtest");
        for capability in ["screenshot", "click", "double_click", "move", "type", "key", "scroll"]
        {
            assert!(port.capabilities().contains(&capability));
        }
        assert_eq!(x_button(Button::Left), 1);
        assert_eq!(x_button(Button::Middle), 2);
        assert_eq!(x_button(Button::Right), 3);
    }

    /// Real-server proof: spawn Xvfb, map a test window that records
    /// the events it receives, then drive it through the product
    /// `DesktopPort` — screenshot, move, click, double click, type
    /// (ASCII + Korean), key with modifier, scroll — and assert the
    /// window actually saw each one. Skips only when Xvfb is absent.
    #[test]
    fn xvfb_end_to_end_input_and_capture() {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::*;
    use x11rb::wrapper::ConnectionExt as _;
        use x11rb::protocol::Event;
        // xproto::* also exports a Button type; ours wins explicitly.
        use super::super::Button;

        let Some((mut xvfb, display)) = spawn_xvfb() else {
            eprintln!("Xvfb가 없어 리눅스 데스크톱 e2e를 건너뜁니다");
            return;
        };
        std::env::set_var("DISPLAY", &display);
        // No AT-SPI bus: the accessibility surface must be the X11
        // window-tree fallback, deterministically.
        std::env::set_var("AT_SPI_BUS_ADDRESS", "unix:path=/nonexistent-atspi-bus");

        // Test window on its own connection, recording events.
        let events: std::sync::Arc<Mutex<Vec<String>>> = std::sync::Arc::default();
        let recorder = std::sync::Arc::clone(&events);
        let window_display = display.clone();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<u32>();
        let window_thread = std::thread::spawn(move || {
            let (conn, screen) = x11rb::connect(Some(&window_display)).unwrap();
            let root = conn.setup().roots[screen].root;
            let window = conn.generate_id().unwrap();
            conn.create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                window,
                root,
                100,
                100,
                400,
                300,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new()
                    .background_pixel(0x3366cc)
                    .event_mask(
                        EventMask::BUTTON_PRESS
                            | EventMask::BUTTON_RELEASE
                            | EventMask::KEY_PRESS
                            | EventMask::POINTER_MOTION
                            | EventMask::EXPOSURE,
                    ),
            )
            .unwrap();
            conn.change_property8(
                PropMode::REPLACE,
                window,
                AtomEnum::WM_NAME,
                AtomEnum::STRING,
                b"DOMINION linux desktop e2e",
            )
            .unwrap();
            conn.map_window(window).unwrap();
            conn.flush().unwrap();
            ready_tx.send(window).unwrap();
            // Record until the test drops the server.
            while let Ok(event) = conn.wait_for_event() {
                let line = match event {
                    Event::ButtonPress(e) => {
                        format!("button-press:{}:{},{}", e.detail, e.root_x, e.root_y)
                    }
                    Event::ButtonRelease(e) => {
                        format!("button-release:{}:{},{}", e.detail, e.root_x, e.root_y)
                    }
                    Event::MotionNotify(e) => {
                        format!("motion:{},{}", e.root_x, e.root_y)
                    }
                    Event::KeyPress(e) => {
                        // Fresh mapping lookup per event, like a real
                        // toolkit after MappingNotify.
                        let setup = conn.setup();
                        let reply = conn
                            .get_keyboard_mapping(
                                setup.min_keycode,
                                setup.max_keycode - setup.min_keycode + 1,
                            )
                            .unwrap()
                            .reply()
                            .unwrap();
                        let per = usize::from(reply.keysyms_per_keycode);
                        let index = usize::from(e.detail - setup.min_keycode) * per;
                        let level = if e.state.contains(KeyButMask::SHIFT) {
                            1
                        } else {
                            0
                        };
                        let keysym = reply.keysyms.get(index + level).copied().unwrap_or(0);
                        format!(
                            "key:{keysym:#x}:ctrl={}",
                            e.state.contains(KeyButMask::CONTROL)
                        )
                    }
                    _ => continue,
                };
                recorder.lock().unwrap().push(line);
            }
        });
        let _window = ready_rx.recv().unwrap();
        // Let the window map before capturing/clicking it.
        std::thread::sleep(std::time::Duration::from_millis(200));

        let port = LinuxDesktop::new().expect("Xvfb 연결 실패");
        assert_eq!(port.screen_size().unwrap(), (1280, 800));

        let shot = port.screenshot().unwrap();
        assert_eq!((shot.width, shot.height), (1280, 800));
        let encoded = shot
            .data_url
            .strip_prefix("data:image/png;base64,")
            .expect("PNG data URL 아님");
        let png_bytes = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            encoded,
        )
        .unwrap();
        assert_eq!(&png_bytes[..8], b"\x89PNG\r\n\x1a\n");
        eprintln!(
            "e2e screenshot {}x{} png={} bytes data_url={} chars",
            shot.width,
            shot.height,
            png_bytes.len(),
            shot.data_url.len()
        );

        port.move_mouse(300, 250).unwrap();
        port.click(300, 250, Button::Left).unwrap();
        port.double_click(320, 260, Button::Right).unwrap();
        port.scroll(2).unwrap();
        port.scroll(-1).unwrap();
        // Focus the test window, then type into it.
        let x11 = X11::connect_from_env().unwrap();
        x11.focus_window(_window).unwrap();
        port.type_text("Hi한").unwrap();
        port.press_key("a", &["ctrl".to_string()]).unwrap();
        port.press_key("Return", &[]).unwrap();
        assert!(port.click(1280, 0, Button::Left).is_err(), "화면 밖 클릭 거부");
        assert!(port.press_key("nonsense", &[]).is_err());

        // Wait for the recorder to catch up.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let seen = events.lock().unwrap().clone();
            if seen.iter().any(|l| l == "key:0xff0d:ctrl=false")
                || std::time::Instant::now() > deadline
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let seen = events.lock().unwrap().clone();
        eprintln!("e2e events: {seen:?}");
        assert!(seen.iter().any(|l| l == "motion:300,250"), "{seen:?}");
        assert!(
            seen.iter().any(|l| l == "button-press:1:300,250"),
            "{seen:?}"
        );
        assert_eq!(
            seen.iter()
                .filter(|l| l.as_str() == "button-press:3:320,260")
                .count(),
            2,
            "double click: {seen:?}"
        );
        assert_eq!(
            seen.iter()
                .filter(|l| l.starts_with("button-press:5:"))
                .count(),
            2,
            "scroll down 2: {seen:?}"
        );
        assert_eq!(
            seen.iter()
                .filter(|l| l.starts_with("button-press:4:"))
                .count(),
            1,
            "scroll up 1: {seen:?}"
        );
        // 'H' is shift+h, 'i' plain, '한' via temporary keycode binding.
        assert!(seen.iter().any(|l| l == "key:0x48:ctrl=false"), "{seen:?}");
        assert!(seen.iter().any(|l| l == "key:0x69:ctrl=false"), "{seen:?}");
        let han = format!("key:{:#x}:ctrl=false", 0x0100_0000 + '한' as u32);
        assert!(seen.iter().any(|l| l == &han), "{seen:?}");
        assert!(seen.iter().any(|l| l == "key:0x61:ctrl=true"), "{seen:?}");
        assert!(seen.iter().any(|l| l == "key:0xff0d:ctrl=false"), "{seen:?}");

        // The actual `computer` tool path: status, screenshot,
        // snapshot, click and type by ref, through execute().
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let status = runtime
            .block_on(super::super::execute("status", &serde_json::json!({})))
            .unwrap();
        eprintln!("computer status: {status}");
        assert_eq!(status["backend"], "linux-x11-xtest");
        assert_eq!(status["screen"]["width"], 1280);
        assert_eq!(status["accessibility"]["backend"], "linux-x11-windows");
        assert_eq!(status["accessibility"]["permission"], "granted");
        let shot = runtime
            .block_on(super::super::execute("screenshot", &serde_json::json!({})))
            .unwrap();
        assert_eq!(shot["width"], 1280);
        assert!(shot["dataUrl"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));
        let snapshot = runtime
            .block_on(super::super::execute("snapshot", &serde_json::json!({})))
            .unwrap();
        eprintln!("computer snapshot: {snapshot}");
        assert_eq!(snapshot["backend"], "linux-x11-windows");
        let reference = snapshot["elements"][0]["ref"].as_str().unwrap().to_string();
        // Per-app consent: the test window must be approved first,
        // exactly like a real app (session-only decision).
        let app = snapshot["elements"][0]["app"].as_str().unwrap().to_string();
        assert!(!app.is_empty(), "snapshot element must name its app");
        runtime
            .block_on(super::super::execute(
                "consent_decide",
                &serde_json::json!({"app": app, "decision": "allow", "remember": false}),
            ))
            .unwrap();
        assert_eq!(snapshot["elements"][0]["name"], "DOMINION linux desktop e2e");
        let clicked = runtime
            .block_on(super::super::execute(
                "click",
                &serde_json::json!({"ref": reference}),
            ))
            .unwrap();
        assert_eq!(clicked["via"], "accessibility");
        let typed = runtime
            .block_on(super::super::execute(
                "type",
                &serde_json::json!({"ref": reference, "text": "Z"}),
            ))
            .unwrap();
        assert_eq!(typed["via"], "accessibility");
        std::thread::sleep(std::time::Duration::from_millis(300));
        let seen = events.lock().unwrap().clone();
        eprintln!("events after computer tool: {seen:?}");
        assert!(
            seen.iter()
                .filter(|l| l.as_str() == "button-press:1:300,250")
                .count()
                >= 2,
            "{seen:?}"
        );
        assert!(seen.iter().any(|l| l == "key:0x5a:ctrl=false"), "{seen:?}");

        let _ = xvfb.kill();
        let _ = xvfb.wait();
        drop(window_thread);
    }

    fn spawn_xvfb() -> Option<(std::process::Child, String)> {
        use std::io::BufRead;
        // -displayfd lets the server pick a free display atomically,
        // so parallel test binaries never share (or steal) a screen.
        let mut child = std::process::Command::new("Xvfb")
            .args(["-displayfd", "1", "-screen", "0", "1280x800x24"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.take()?)
            .read_line(&mut line)
            .ok()?;
        let display = format!(":{}", line.trim());
        for _ in 0..50 {
            if X11::connect(&display).is_ok() {
                return Some((child, display));
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let _ = child.kill();
        None
    }
}
