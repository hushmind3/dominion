//! Real AT-SPI against a real GTK application: Xvfb + private D-Bus
//! session + `at-spi-bus-launcher` + a Python/GTK probe app with a
//! '저장 버튼' button and an entry. The product backend must read the
//! tree (application → frame → button/entry), mint snapshot refs,
//! Press the button (the app records the click) and SetValue the
//! entry (the app records the text). Also proves `platform_backend`
//! prefers AT-SPI when the bus actually answers.
//!
//! Skips only when the desktop pieces (Xvfb, dbus-daemon,
//! at-spi-bus-launcher, python3-gi/GTK) are not installed.
#![cfg(target_os = "linux")]

use dominion_accessibility::linux::AtSpiBackend;
use dominion_accessibility::x11::X11;
use dominion_accessibility::{
    platform_backend, AccessibilityBackend, AccessibilitySession, ElementAction, ElementNode,
    Role,
};
use std::io::BufRead;
use std::process::{Child, Command, Stdio};

struct Guard(Vec<Child>);
impl Drop for Guard {
    fn drop(&mut self) {
        for child in &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn have(program: &str) -> bool {
    Command::new("which")
        .arg(program)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn spawn_xvfb() -> Option<(Child, String)> {
    let mut child = Command::new("Xvfb")
        .args(["-displayfd", "1", "-screen", "0", "1280x800x24"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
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

fn flatten<'a>(roots: &'a [ElementNode], out: &mut Vec<&'a ElementNode>) {
    for node in roots {
        out.push(node);
        flatten(&node.children, out);
    }
}

#[test]
fn atspi_reads_gtk_tree_and_presses_real_button() {
    if !have("Xvfb")
        || !have("dbus-daemon")
        || !std::path::Path::new("/usr/libexec/at-spi-bus-launcher").exists()
    {
        eprintln!("Xvfb/dbus/at-spi-bus-launcher가 없어 GTK AT-SPI e2e를 건너뜁니다");
        return;
    }
    let gtk_probe = Command::new("python3")
        .args([
            "-c",
            "import gi; gi.require_version('Gtk','3.0'); from gi.repository import Gtk",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if !gtk_probe.is_ok_and(|status| status.success()) {
        eprintln!("python3-gi/GTK가 없어 GTK AT-SPI e2e를 건너뜁니다");
        return;
    }

    let Some((xvfb, display)) = spawn_xvfb() else {
        eprintln!("Xvfb를 띄우지 못해 GTK AT-SPI e2e를 건너뜁니다");
        return;
    };
    let mut guard = Guard(vec![xvfb]);

    // Private session bus.
    let dbus = Command::new("dbus-daemon")
        .args(["--session", "--print-address=1", "--print-pid=1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("dbus-daemon 실행 실패");
    let mut dbus = dbus;
    let mut reader = std::io::BufReader::new(dbus.stdout.take().unwrap());
    let mut address = String::new();
    reader.read_line(&mut address).unwrap();
    let address = address.trim().to_string();
    assert!(!address.is_empty(), "dbus 주소 없음");
    guard.0.push(dbus);

    let session_env = [
        ("DISPLAY", display.as_str()),
        ("DBUS_SESSION_BUS_ADDRESS", address.as_str()),
    ];

    // Accessibility bus.
    let launcher = Command::new("/usr/libexec/at-spi-bus-launcher")
        .arg("--launch-immediately")
        .envs(session_env)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("at-spi-bus-launcher 실행 실패");
    guard.0.push(launcher);

    // GTK probe app.
    let dir = std::env::temp_dir().join(format!("dominion-atspi-gtk-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let click_log = dir.join("clicks.log");
    let entry_log = dir.join("entry.txt");
    let script = dir.join("gtk_probe.py");
    std::fs::write(
        &script,
        r#"
import os, gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk

win = Gtk.Window(title="DOMINION probe app")
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
win.add(box)
button = Gtk.Button(label="저장 버튼")
def on_click(_b):
    with open(os.environ["PROBE_CLICKS"], "a") as f:
        f.write("clicked\n")
button.connect("clicked", on_click)
box.pack_start(button, False, False, 0)
entry = Gtk.Entry()
entry.set_placeholder_text("제목 입력")
def on_changed(e):
    with open(os.environ["PROBE_ENTRY"], "w") as f:
        f.write(e.get_text())
entry.connect("changed", on_changed)
box.pack_start(entry, False, False, 0)
win.set_default_size(400, 200)
win.show_all()
Gtk.main()
"#,
    )
    .unwrap();
    let app = Command::new("python3")
        .arg(&script)
        .envs(session_env)
        .env("PROBE_CLICKS", &click_log)
        .env("PROBE_ENTRY", &entry_log)
        .env("NO_AT_BRIDGE", "0")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("GTK 프로브 앱 실행 실패");
    guard.0.push(app);

    // Product code connects the way production does: session bus →
    // org.a11y.Bus GetAddress → accessibility bus.
    std::env::set_var("DISPLAY", &display);
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &address);
    std::env::remove_var("AT_SPI_BUS_ADDRESS");

    // Wait for the app to register and expose its button.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let mut backend = loop {
        if let Ok(mut candidate) = AtSpiBackend::connect() {
            if let Ok(tree) = candidate.tree(None) {
                let mut flat = Vec::new();
                flatten(&tree, &mut flat);
                if flat
                    .iter()
                    .any(|n| n.role == Role::Button && n.name == "저장 버튼")
                {
                    break candidate;
                }
            }
        }
        assert!(
            std::time::Instant::now() < deadline,
            "GTK 앱이 AT-SPI 트리에 나타나지 않음"
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    };

    let tree = backend.tree(None).unwrap();
    let mut flat = Vec::new();
    flatten(&tree, &mut flat);
    eprintln!(
        "atspi tree nodes={} roles={:?}",
        flat.len(),
        flat.iter()
            .map(|n| format!("{}:{}", n.role.as_str(), n.name))
            .collect::<Vec<_>>()
    );
    assert!(flat.iter().any(|n| n.name == "DOMINION probe app"));
    let button = flat
        .iter()
        .find(|n| n.role == Role::Button && n.name == "저장 버튼")
        .expect("저장 버튼 없음");
    assert!(button.enabled);
    assert!(button.bounds.is_some(), "버튼 bounds 없음: {button:?}");
    let entry = flat
        .iter()
        .find(|n| matches!(n.role, Role::TextField | Role::TextArea))
        .expect("Entry(text field) 없음");
    eprintln!(
        "button bounds={:?} entry name={:?} bounds={:?}",
        button.bounds, entry.name, entry.bounds
    );

    // AT-SPI answers, so platform_backend must prefer it over X11.
    let preferred = platform_backend().expect("platform_backend 실패");
    assert_eq!(preferred.name(), "linux-atspi");

    // Snapshot → ref → Press: the app must record a real click.
    let mut session = AccessibilitySession::new(backend);
    let snapshot = session.snapshot(None).unwrap();
    eprintln!(
        "snapshot backend={} total_nodes={} elements={:?}",
        snapshot.backend,
        snapshot.total_nodes,
        snapshot
            .elements
            .iter()
            .map(|e| format!("{}:{}:{}", e.element_ref.id, e.role.as_str(), e.name))
            .collect::<Vec<_>>()
    );
    let button_ref = snapshot
        .elements
        .iter()
        .find(|e| e.role == Role::Button && e.name == "저장 버튼")
        .expect("스냅샷에 버튼 없음")
        .element_ref
        .clone();
    session.act(&button_ref, &ElementAction::Press).unwrap();

    let entry_ref = snapshot
        .elements
        .iter()
        .find(|e| matches!(e.role, Role::TextField | Role::TextArea))
        .expect("스냅샷에 입력칸 없음")
        .element_ref
        .clone();
    session
        .act(&entry_ref, &ElementAction::SetValue("새 제목".into()))
        .unwrap();

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let clicks = std::fs::read_to_string(&click_log).unwrap_or_default();
        let entry_text = std::fs::read_to_string(&entry_log).unwrap_or_default();
        if clicks.contains("clicked") && entry_text == "새 제목" {
            eprintln!("gtk app recorded clicks={clicks:?} entry={entry_text:?}");
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "GTK 앱이 클릭/입력을 기록하지 않음: clicks={clicks:?} entry={entry_text:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }

    let _ = std::fs::remove_dir_all(&dir);
}
