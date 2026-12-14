//! Linux X11 window-tree backend — the accessibility fallback when
//! there is no AT-SPI bus.
//!
//! AT-SPI remains the primary Linux backend: it sees inside
//! applications (buttons, entries). When the bus is absent (no
//! `at-spi2-core`, headless Xvfb, minimal window managers) this
//! backend still gives the ladder a real tree: top-level windows from
//! `_NET_CLIENT_LIST` (or the root window's children when no window
//! manager publishes one), each with its name (`_NET_WM_NAME` /
//! `WM_NAME`), class, pid and absolute bounds, and child windows
//! nested under it.
//!
//! Actions are physical, through the shared XTest layer
//! ([`crate::x11`]): Press clicks the window centre, Focus sets the
//! input focus, SetValue focuses then types. A window node advertises
//! the `press` action so snapshot pruning keeps it as an actionable
//! element with a generation-bound ref, exactly like an AT-SPI button.

use crate::linux::AtSpiBackend;
use crate::x11::X11;
use crate::{
    A11yError, AccessibilityBackend, Bounds, ElementAction, ElementNode, PermissionStatus,
    Result, Role, MAX_TREE_NODES,
};
use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt as _, MapState};

const NATIVE_PREFIX: &str = "x11:window:";

pub struct X11WindowBackend {
    x11: X11,
}

impl X11WindowBackend {
    pub fn connect() -> Result<Self> {
        X11::connect_from_env()
            .map(|x11| X11WindowBackend { x11 })
            .map_err(A11yError::Unavailable)
    }

    pub fn connect_display(display: &str) -> Result<Self> {
        X11::connect(display)
            .map(|x11| X11WindowBackend { x11 })
            .map_err(A11yError::Unavailable)
    }

    fn atom(&self, name: &str) -> Result<Atom> {
        self.x11.atom(name).map_err(A11yError::Backend)
    }

    /// UTF-8 / Latin-1 string property, empty when absent.
    fn string_property(&self, window: u32, property: Atom) -> String {
        let Ok(reply) = self.x11.property(window, property, AtomEnum::ANY.into(), 1024) else {
            return String::new();
        };
        if reply.format != 8 || reply.value.is_empty() {
            return String::new();
        }
        // WM_NAME may be COMPOUND_TEXT; lossy UTF-8 still recovers the
        // common ASCII/UTF-8 cases, and _NET_WM_NAME is tried first.
        String::from_utf8_lossy(&reply.value)
            .trim_end_matches('\0')
            .to_string()
    }

    fn cardinal_property(&self, window: u32, property: Atom) -> Option<u32> {
        let reply = self.x11.property(window, property, AtomEnum::ANY.into(), 1).ok()?;
        let value = reply.value32()?.next();
        value
    }

    fn window_name(&self, window: u32) -> String {
        if let Ok(net_name) = self.atom("_NET_WM_NAME") {
            let name = self.string_property(window, net_name);
            if !name.is_empty() {
                return name;
            }
        }
        self.string_property(window, AtomEnum::WM_NAME.into())
    }

    /// (instance, class) from WM_CLASS, either may be empty.
    fn window_class(&self, window: u32) -> (String, String) {
        let raw = self.string_property(window, AtomEnum::WM_CLASS.into());
        let mut parts = raw.split('\0');
        let instance = parts.next().unwrap_or("").to_string();
        let class = parts.next().unwrap_or("").to_string();
        (instance, class)
    }

    fn is_viewable(&self, window: u32) -> bool {
        self.x11
            .conn()
            .get_window_attributes(window)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .is_some_and(|attrs| attrs.map_state == MapState::VIEWABLE)
    }

    fn is_desktop_or_dock(&self, window: u32) -> bool {
        let (Ok(type_atom), Ok(desktop), Ok(dock)) = (
            self.atom("_NET_WM_WINDOW_TYPE"),
            self.atom("_NET_WM_WINDOW_TYPE_DESKTOP"),
            self.atom("_NET_WM_WINDOW_TYPE_DOCK"),
        ) else {
            return false;
        };
        let Ok(reply) = self.x11.property(window, type_atom, AtomEnum::ATOM.into(), 16) else {
            return false;
        };
        reply
            .value32()
            .is_some_and(|mut types| types.any(|t| t == desktop || t == dock))
    }

    /// Absolute bounds via geometry + translation to the root window.
    fn bounds(&self, window: u32) -> Option<Bounds> {
        let geometry = self
            .x11
            .conn()
            .get_geometry(window)
            .ok()?
            .reply()
            .ok()?;
        let translated = self
            .x11
            .conn()
            .translate_coordinates(window, self.x11.root(), 0, 0)
            .ok()?
            .reply()
            .ok()?;
        Some(Bounds {
            x: i32::from(translated.dst_x),
            y: i32::from(translated.dst_y),
            width: u32::from(geometry.width),
            height: u32::from(geometry.height),
        })
    }

    fn children_of(&self, window: u32) -> Vec<u32> {
        self.x11
            .conn()
            .query_tree(window)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| reply.children)
            .unwrap_or_default()
    }

    /// Top-level windows: the window manager's client list when one
    /// exists, otherwise the root's viewable children (bare Xvfb).
    fn top_level_windows(&self) -> Vec<u32> {
        if let Ok(client_list) = self.atom("_NET_CLIENT_LIST") {
            if let Ok(reply) = self.x11.property(
                self.x11.root(),
                client_list,
                AtomEnum::WINDOW.into(),
                MAX_TREE_NODES as u32,
            ) {
                if let Some(windows) = reply.value32() {
                    let windows: Vec<u32> = windows
                        .filter(|&window| self.is_viewable(window))
                        .collect();
                    if !windows.is_empty() {
                        return windows;
                    }
                }
            }
        }
        self.children_of(self.x11.root())
            .into_iter()
            .filter(|&window| self.is_viewable(window))
            .collect()
    }

    fn node(
        &self,
        window: u32,
        top_level: bool,
        focused: u32,
        budget: &mut usize,
        depth: usize,
    ) -> Option<ElementNode> {
        if *budget == 0 || depth > 16 {
            return None;
        }
        let bounds = self.bounds(window)?;
        if bounds.width == 0 || bounds.height == 0 {
            return None;
        }
        *budget -= 1;
        let (instance, class) = self.window_class(window);
        let mut app = if !class.is_empty() {
            class.clone()
        } else {
            instance.clone()
        };
        let mut name = self.window_name(window);
        if name.is_empty() {
            name = if !app.is_empty() {
                app.clone()
            } else {
                format!("이름 없는 창 ({window:#x})")
            };
        }
        if app.is_empty() {
            // No WM_CLASS: the window title is the only identity
            // the consent gate can approve or refuse by.
            app = name.clone();
        }
        let pid = self
            .atom("_NET_WM_PID")
            .ok()
            .and_then(|atom| self.cardinal_property(window, atom));
        let mut node = ElementNode {
            native_id: format!("{NATIVE_PREFIX}{window}"),
            role: Role::Window,
            name,
            value: None,
            bounds: Some(bounds),
            enabled: true,
            focused: window == focused,
            checked: None,
            // Only top-level windows are snapshot-actionable; child
            // windows are tree context (pressing one by native id
            // still works, it just does not mint a ref).
            actions: if top_level {
                vec!["press".into(), "focus".into(), "set_value".into()]
            } else {
                Vec::new()
            },
            pid,
            app,
            children: Vec::new(),
        };
        for child in self.children_of(window) {
            if *budget == 0 {
                break;
            }
            if !self.is_viewable(child) {
                continue;
            }
            if let Some(child_node) = self.node(child, false, focused, budget, depth + 1) {
                node.children.push(child_node);
            }
        }
        Some(node)
    }

    fn parse_native_id(native_id: &str) -> Result<u32> {
        native_id
            .strip_prefix(NATIVE_PREFIX)
            .and_then(|rest| rest.parse::<u32>().ok())
            .ok_or_else(|| {
                A11yError::StaleRef(format!("알 수 없는 X11 창 ID입니다: {native_id}"))
            })
    }
}

impl AccessibilityBackend for X11WindowBackend {
    fn name(&self) -> &'static str {
        "linux-x11-windows"
    }

    fn permission(&mut self) -> PermissionStatus {
        // Connecting already probed XTest; reaching the root window
        // geometry is the remaining liveness check.
        match self.bounds(self.x11.root()) {
            Some(_) => PermissionStatus::Granted,
            None => PermissionStatus::Unavailable {
                guidance_ko: "X11 루트 창에 접근할 수 없습니다.".into(),
            },
        }
    }

    fn tree(&mut self, app_filter: Option<&str>) -> Result<Vec<ElementNode>> {
        let focused = self.x11.focused_window().unwrap_or(0);
        let mut budget = MAX_TREE_NODES;
        let mut roots = Vec::new();
        for window in self.top_level_windows() {
            if budget == 0 {
                break;
            }
            if self.is_desktop_or_dock(window) {
                continue;
            }
            let Some(node) = self.node(window, true, focused, &mut budget, 0) else {
                continue;
            };
            if let Some(filter) = app_filter {
                let needle = filter.to_lowercase();
                if !node.name.to_lowercase().contains(&needle)
                    && !node.app.to_lowercase().contains(&needle)
                {
                    continue;
                }
            }
            roots.push(node);
        }
        Ok(roots)
    }

    fn perform(&mut self, native_id: &str, action: &ElementAction) -> Result<()> {
        let window = Self::parse_native_id(native_id)?;
        // A dead window id is a stale ref, never a blind click.
        let bounds = self.bounds(window).ok_or_else(|| {
            A11yError::StaleRef(format!("X11 창 {window:#x}가 사라졌습니다."))
        })?;
        match action {
            ElementAction::Press | ElementAction::Toggle => {
                let (cx, cy) = bounds.center();
                if cx < 0 || cy < 0 {
                    return Err(A11yError::NotActionable(
                        "창 중심이 화면 밖에 있습니다.".into(),
                    ));
                }
                self.x11
                    .click(cx as u32, cy as u32, 1)
                    .map_err(A11yError::Backend)
            }
            ElementAction::Focus => self.x11.focus_window(window).map_err(A11yError::Backend),
            ElementAction::SetValue(value) => {
                self.x11.focus_window(window).map_err(A11yError::Backend)?;
                self.x11.type_text(value).map_err(A11yError::Backend)
            }
        }
    }
}

/// Linux assembly: AT-SPI first (it sees inside applications); when
/// the bus is absent or its registry does not answer, this X11
/// window-tree backend takes over. Both failing reports both reasons.
pub fn platform_backend() -> Result<Box<dyn AccessibilityBackend + Send>> {
    match AtSpiBackend::connect() {
        Ok(mut atspi) => {
            if matches!(atspi.permission(), PermissionStatus::Granted) {
                return Ok(Box::new(atspi));
            }
            match X11WindowBackend::connect() {
                Ok(x11) => Ok(Box::new(x11)),
                // No X11 either: keep AT-SPI so status shows its guidance.
                Err(_) => Ok(Box::new(atspi)),
            }
        }
        Err(atspi_error) => match X11WindowBackend::connect() {
            Ok(x11) => Ok(Box::new(x11)),
            Err(x11_error) => Err(A11yError::Unavailable(format!(
                "AT-SPI를 쓸 수 없습니다({atspi_error}); X11 폴백도 쓸 수 없습니다({x11_error})"
            ))),
        },
    }
}
