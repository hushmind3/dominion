//! X11 window-tree fallback, end to end on a real X server (Xvfb):
//! a mapped test window must appear in the backend tree with name and
//! bounds, mint a snapshot ref, and receive a real centre click,
//! focus and typed text through `perform`. Also proves
//! `platform_backend` falls back to X11 when the AT-SPI bus address
//! is bogus, and that root capture returns the window's pixels.
//!
//! Skips only when Xvfb is not installed; on a machine with Xvfb a
//! failure here is a real failure.
#![cfg(target_os = "linux")]

use dominion_accessibility::linux_x11::X11WindowBackend;
use dominion_accessibility::x11::X11;
use dominion_accessibility::{
    platform_backend, AccessibilityBackend, AccessibilitySession, ElementAction, Role,
};
use std::io::BufRead;
use std::sync::Mutex;

fn spawn_xvfb() -> Option<(std::process::Child, String)> {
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

#[test]
fn x11_window_tree_snapshot_press_focus_and_set_value() {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::*;
    use x11rb::wrapper::ConnectionExt as _;
    use x11rb::protocol::Event;

    let Some((mut xvfb, display)) = spawn_xvfb() else {
        eprintln!("Xvfb가 없어 X11 폴백 e2e를 건너뜁니다");
        return;
    };
    std::env::set_var("DISPLAY", &display);
    // Force the AT-SPI path to fail so platform_backend must fall back.
    std::env::set_var("AT_SPI_BUS_ADDRESS", "unix:path=/nonexistent-atspi-bus");

    let events: std::sync::Arc<Mutex<Vec<String>>> = std::sync::Arc::default();
    let recorder = std::sync::Arc::clone(&events);
    let window_display = display.clone();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<u32>();
    std::thread::spawn(move || {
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
                        | EventMask::KEY_PRESS
                        | EventMask::FOCUS_CHANGE
                        | EventMask::EXPOSURE,
                ),
        )
        .unwrap();
        let net_name = conn
            .intern_atom(false, b"_NET_WM_NAME")
            .unwrap()
            .reply()
            .unwrap()
            .atom;
        let utf8 = conn
            .intern_atom(false, b"UTF8_STRING")
            .unwrap()
            .reply()
            .unwrap()
            .atom;
        conn.change_property8(
            PropMode::REPLACE,
            window,
            net_name,
            utf8,
            "DOMINION 테스트 창".as_bytes(),
        )
        .unwrap();
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"probe\0ProbeApp\0",
        )
        .unwrap();
        conn.map_window(window).unwrap();
        conn.flush().unwrap();
        ready_tx.send(window).unwrap();
        while let Ok(event) = conn.wait_for_event() {
            let line = match event {
                Event::ButtonPress(e) => {
                    format!("button:{}:{},{}", e.detail, e.root_x, e.root_y)
                }
                Event::KeyPress(e) => {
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
                    format!(
                        "key:{:#x}",
                        reply.keysyms.get(index + level).copied().unwrap_or(0)
                    )
                }
                Event::FocusIn(_) => "focus-in".to_string(),
                _ => continue,
            };
            recorder.lock().unwrap().push(line);
        }
    });
    let window_id = ready_rx.recv().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(200));

    // platform_backend: AT-SPI bogus → X11 fallback, by name.
    let fallback = platform_backend().expect("X11 폴백 조립 실패");
    assert_eq!(fallback.name(), "linux-x11-windows");

    // Tree: the test window, named, classed, bounded.
    let mut backend = X11WindowBackend::connect_display(&display).unwrap();
    let tree = backend.tree(None).unwrap();
    let total: usize = tree.iter().map(|n| 1 + n.children.len()).sum();
    eprintln!(
        "x11 tree roots={} total_nodes={} names={:?}",
        tree.len(),
        total,
        tree.iter().map(|n| n.name.clone()).collect::<Vec<_>>()
    );
    let node = tree
        .iter()
        .find(|n| n.name == "DOMINION 테스트 창")
        .expect("테스트 창이 트리에 없음");
    assert_eq!(node.role, Role::Window);
    assert_eq!(node.app, "ProbeApp");
    let bounds = node.bounds.expect("창 bounds 없음");
    assert_eq!(
        (bounds.x, bounds.y, bounds.width, bounds.height),
        (100, 100, 400, 300)
    );
    assert_eq!(node.native_id, format!("x11:window:{window_id}"));

    // App filter narrows, and a non-matching filter empties.
    assert_eq!(backend.tree(Some("probeapp")).unwrap().len(), 1);
    assert!(backend.tree(Some("없는앱")).unwrap().is_empty());

    // Capture: window centre pixel is the background colour.
    let x11 = X11::connect(&display).unwrap();
    let (width, height, rgba) = x11.capture_rgba().unwrap();
    assert_eq!((width, height), (1280, 800));
    let centre = ((250 * width + 300) * 4) as usize;
    assert_eq!(&rgba[centre..centre + 3], &[0x33, 0x66, 0xcc]);
    eprintln!("capture {width}x{height} rgba={} bytes centre={:02x?}", rgba.len(), &rgba[centre..centre + 3]);

    // Session snapshot mints a ref for the window; Press clicks its
    // centre (300, 250) for real.
    let mut session = AccessibilitySession::new(backend);
    let snapshot = session.snapshot(None).unwrap();
    eprintln!(
        "snapshot backend={} total_nodes={} elements={}",
        snapshot.backend,
        snapshot.total_nodes,
        snapshot.elements.len()
    );
    assert_eq!(snapshot.backend, "linux-x11-windows");
    let element = snapshot
        .elements
        .iter()
        .find(|e| e.name == "DOMINION 테스트 창")
        .expect("스냅샷에 창 요소 없음");
    let reference = element.element_ref.clone();
    session.act(&reference, &ElementAction::Press).unwrap();
    session.act(&reference, &ElementAction::Focus).unwrap();
    assert_eq!(x11.focused_window().unwrap(), window_id);
    session
        .act(&reference, &ElementAction::SetValue("Hi한".into()))
        .unwrap();

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let seen = events.lock().unwrap().clone();
        if seen.len() >= 5 || std::time::Instant::now() > deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let seen = events.lock().unwrap().clone();
    eprintln!("window events: {seen:?}");
    assert!(seen.iter().any(|l| l == "button:1:300,250"), "{seen:?}");
    assert!(seen.iter().any(|l| l == "focus-in"), "{seen:?}");
    assert!(seen.iter().any(|l| l == "key:0x48"), "{seen:?}"); // H
    assert!(seen.iter().any(|l| l == "key:0x69"), "{seen:?}"); // i
    let han = format!("key:{:#x}", 0x0100_0000 + '한' as u32);
    assert!(seen.iter().any(|l| l == &han), "{seen:?}");

    // Dead window id is a stale ref, not a blind click.
    let mut backend = X11WindowBackend::connect_display(&display).unwrap();
    assert!(backend
        .perform("x11:window:999999", &ElementAction::Press)
        .is_err());
    assert!(backend.perform("bogus", &ElementAction::Press).is_err());

    let _ = xvfb.kill();
    let _ = xvfb.wait();
}
