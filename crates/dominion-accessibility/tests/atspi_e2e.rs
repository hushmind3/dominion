//! Real AT-SPI wire-protocol test: a fake accessibility service on a
//! private dbus-daemon, driven through the actual backend + session.
//! This VM has no graphical session, so this is the honest substitute
//! for a live desktop — same D-Bus interfaces, same call shapes.
//! Skips (passes vacuously) only when dbus-daemon is absent.

#![cfg(target_os = "linux")]

use dominion_accessibility::linux::AtSpiBackend;
use dominion_accessibility::{AccessibilitySession, ElementAction, PermissionStatus};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use zbus::blocking::connection::Builder;
use zbus::zvariant::OwnedObjectPath;

#[derive(Default)]
struct State {
    unique_name: Mutex<String>,
    clicks: Mutex<u32>,
    text: Mutex<String>,
    focused: Mutex<bool>,
}

type Shared = Arc<State>;

fn object_ref(state: &Shared, path: &str) -> (String, OwnedObjectPath) {
    (
        state.unique_name.lock().unwrap().clone(),
        OwnedObjectPath::try_from(path).unwrap(),
    )
}

struct Accessible {
    state: Shared,
    name: &'static str,
    role_name: &'static str,
    children: Vec<&'static str>,
}

#[zbus::interface(name = "org.a11y.atspi.Accessible")]
impl Accessible {
    #[zbus(property)]
    fn name(&self) -> String {
        self.name.to_string()
    }
    #[zbus(property)]
    fn child_count(&self) -> i32 {
        self.children.len() as i32
    }
    fn get_children(&self) -> Vec<(String, OwnedObjectPath)> {
        self.children
            .iter()
            .map(|path| object_ref(&self.state, path))
            .collect()
    }
    fn get_role_name(&self) -> String {
        self.role_name.to_string()
    }
    fn get_state(&self) -> Vec<u32> {
        // enabled(8) | sensitive(24) | showing(25) | visible(30), editable(7) for entry
        let mut bits = (1u32 << 8) | (1u32 << 24) | (1u32 << 25) | (1u32 << 30);
        if self.role_name == "entry" {
            bits |= 1u32 << 7;
        }
        vec![bits, 0]
    }
}

struct Component {
    state: Shared,
    extents: (i32, i32, i32, i32),
}

#[zbus::interface(name = "org.a11y.atspi.Component")]
impl Component {
    fn get_extents(&self, _coord_type: u32) -> (i32, i32, i32, i32) {
        self.extents
    }
    fn grab_focus(&self) -> bool {
        *self.state.focused.lock().unwrap() = true;
        true
    }
}

struct Action {
    state: Shared,
}

#[zbus::interface(name = "org.a11y.atspi.Action")]
impl Action {
    #[zbus(property)]
    fn n_actions(&self) -> i32 {
        1
    }
    fn get_actions(&self) -> Vec<(String, String, String)> {
        vec![("click".into(), "클릭".into(), "".into())]
    }
    fn do_action(&self, index: i32) -> bool {
        if index == 0 {
            *self.state.clicks.lock().unwrap() += 1;
            true
        } else {
            false
        }
    }
}

struct EditableText {
    state: Shared,
}

#[zbus::interface(name = "org.a11y.atspi.EditableText")]
impl EditableText {
    fn set_text_contents(&self, text: &str) -> bool {
        *self.state.text.lock().unwrap() = text.to_string();
        true
    }
}

struct Text {
    state: Shared,
}

#[zbus::interface(name = "org.a11y.atspi.Text")]
impl Text {
    #[zbus(property)]
    fn character_count(&self) -> i32 {
        self.state.text.lock().unwrap().chars().count() as i32
    }
    fn get_text(&self, _start: i32, _end: i32) -> String {
        self.state.text.lock().unwrap().clone()
    }
}

fn spawn_bus() -> Option<(Child, String)> {
    let mut child = Command::new("dbus-daemon")
        .args(["--session", "--print-address=1", "--nofork"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let mut reader = BufReader::new(stdout);
    let mut address = String::new();
    reader.read_line(&mut address).ok()?;
    let address = address.trim().to_string();
    if address.is_empty() {
        let _ = child.kill();
        return None;
    }
    Some((child, address))
}

#[test]
fn atspi_backend_snapshots_grounds_and_acts_over_real_dbus() {
    let Some((mut daemon, address)) = spawn_bus() else {
        eprintln!("dbus-daemon 없음: AT-SPI e2e 건너뜀");
        return;
    };

    let state: Shared = Arc::default();
    let accessible = |name, role_name, children| Accessible {
        state: state.clone(),
        name,
        role_name,
        children,
    };
    let server = Builder::address(address.as_str())
        .unwrap()
        .name("org.a11y.atspi.Registry")
        .unwrap()
        .serve_at(
            "/org/a11y/atspi/accessible/root",
            accessible("root", "application", vec!["/app"]),
        )
        .unwrap()
        .serve_at(
            "/app",
            accessible("메모", "application", vec!["/app/window"]),
        )
        .unwrap()
        .serve_at(
            "/app/window",
            accessible("문서", "frame", vec!["/app/window/save", "/app/window/title"]),
        )
        .unwrap()
        .serve_at(
            "/app/window/save",
            accessible("저장", "push button", vec![]),
        )
        .unwrap()
        .serve_at(
            "/app/window/save",
            Component {
                state: state.clone(),
                extents: (10, 20, 80, 30),
            },
        )
        .unwrap()
        .serve_at(
            "/app/window/save",
            Action {
                state: state.clone(),
            },
        )
        .unwrap()
        .serve_at(
            "/app/window/title",
            accessible("제목", "entry", vec![]),
        )
        .unwrap()
        .serve_at(
            "/app/window/title",
            Component {
                state: state.clone(),
                extents: (10, 60, 200, 30),
            },
        )
        .unwrap()
        .serve_at(
            "/app/window/title",
            EditableText {
                state: state.clone(),
            },
        )
        .unwrap()
        .serve_at(
            "/app/window/title",
            Text {
                state: state.clone(),
            },
        )
        .unwrap()
        .build()
        .unwrap();
    *state.unique_name.lock().unwrap() = server
        .unique_name()
        .map(|n| n.to_string())
        .unwrap_or_default();

    let backend = AtSpiBackend::connect_to(&address).unwrap();
    let mut session = AccessibilitySession::new(backend);
    assert_eq!(session.permission(), PermissionStatus::Granted);

    let snapshot = session.snapshot(None).unwrap();
    assert_eq!(snapshot.backend, "linux-atspi");
    let names: Vec<&str> = snapshot.elements.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, vec!["저장", "제목"], "interactive only, tree order");
    assert_eq!(
        snapshot.elements[0].bounds.map(|b| (b.x, b.y, b.width, b.height)),
        Some((10, 20, 80, 30))
    );

    let save = session.ground(&snapshot, "저장 버튼").unwrap();
    session.act(&save, &ElementAction::Press).unwrap();
    assert_eq!(*state.clicks.lock().unwrap(), 1);

    let title = session.ground(&snapshot, "제목 입력").unwrap();
    session
        .act(&title, &ElementAction::SetValue("새 제목".into()))
        .unwrap();
    assert_eq!(state.text.lock().unwrap().as_str(), "새 제목");

    // Value round-trips through the next snapshot.
    let snapshot2 = session.snapshot(None).unwrap();
    let title_el = snapshot2
        .elements
        .iter()
        .find(|e| e.name == "제목")
        .unwrap();
    assert_eq!(title_el.value.as_deref(), Some("새 제목"));
    assert!(!snapshot2.diff.changed.is_empty(), "value change diffed");

    drop(server);
    let _ = daemon.kill();
    let _ = daemon.wait();
}

#[test]
fn atspi_connect_without_bus_is_honest_unavailable() {
    // No session bus in this VM: connect() must refuse, not fake success.
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() {
        return;
    }
    std::env::remove_var("AT_SPI_BUS_ADDRESS");
    match AtSpiBackend::connect() {
        Err(dominion_accessibility::A11yError::Unavailable(_)) => {}
        Err(other) => panic!("예상과 다른 오류: {other}"),
        Ok(_) => panic!("버스 없이 연결 성공으로 보고하면 안 됩니다"),
    }
}
