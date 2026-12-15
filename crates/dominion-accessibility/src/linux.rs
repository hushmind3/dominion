//! Linux AT-SPI backend: speaks `org.a11y.atspi.*` directly over the
//! accessibility D-Bus (zbus transport). No wrapper crate — the wire
//! protocol is the stable contract.
//!
//! Discovery follows the platform: session bus → `org.a11y.Bus`
//! `GetAddress` → dedicated accessibility bus → registry root whose
//! children are applications. In this VM there is no graphical session,
//! so `connect()` honestly reports unavailable; the protocol path is
//! exercised end-to-end against a fake AT-SPI service on a private
//! `dbus-daemon` in the integration tests.

use crate::{
    A11yError, AccessibilityBackend, Bounds, ElementAction, ElementNode, PermissionStatus,
    Result, Role, MAX_TREE_DEPTH, MAX_TREE_NODES,
};
use std::collections::HashMap;
use zbus::blocking::{connection::Builder, Connection};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Type};

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const COMPONENT: &str = "org.a11y.atspi.Component";
const ACTION: &str = "org.a11y.atspi.Action";
const EDITABLE_TEXT: &str = "org.a11y.atspi.EditableText";
const TEXT: &str = "org.a11y.atspi.Text";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT_PATH: &str = "/org/a11y/atspi/accessible/root";

// AT-SPI StateType bit positions (atspi-constants.h).
const STATE_CHECKED: u32 = 4;
const STATE_EDITABLE: u32 = 7;
const STATE_ENABLED: u32 = 8;
const STATE_FOCUSED: u32 = 12;
const STATE_SENSITIVE: u32 = 24;
const STATE_SHOWING: u32 = 25;
const STATE_VISIBLE: u32 = 30;
const STATE_CHECKABLE: u32 = 41;
const STATE_READ_ONLY: u32 = 43;

// AT-SPI CoordType.
const COORD_SCREEN: u32 = 0;

type ObjectRef = (String, OwnedObjectPath);

pub struct AtSpiBackend {
    conn: Connection,
}

impl AtSpiBackend {
    /// Connect via the session bus's accessibility bus address.
    pub fn connect() -> Result<Self> {
        if let Ok(address) = std::env::var("AT_SPI_BUS_ADDRESS") {
            if !address.trim().is_empty() {
                return Self::connect_to(&address);
            }
        }
        let session = Connection::session().map_err(|e| {
            A11yError::Unavailable(format!(
                "세션 버스에 연결할 수 없습니다(그래픽 세션이 없을 수 있습니다): {e}"
            ))
        })?;
        let reply = session
            .call_method(
                Some("org.a11y.Bus"),
                "/org/a11y/bus",
                Some("org.a11y.Bus"),
                "GetAddress",
                &(),
            )
            .map_err(|e| {
                A11yError::Unavailable(format!(
                    "접근성 버스 주소를 얻지 못했습니다. 데스크톱 접근성이 켜져 있는지 확인하세요: {e}"
                ))
            })?;
        let address: String = reply
            .body()
            .deserialize()
            .map_err(|e| A11yError::Backend(format!("버스 주소 해석 실패: {e}")))?;
        Self::connect_to(&address)
    }

    /// Connect to a known accessibility-bus address (tests, containers
    /// with a forwarded bus).
    pub fn connect_to(address: &str) -> Result<Self> {
        let parsed: zbus::Address = address
            .parse()
            .map_err(|e| A11yError::Unavailable(format!("버스 주소가 잘못됐습니다: {e}")))?;
        let conn = Builder::address(parsed)
            .map_err(|e| A11yError::Unavailable(e.to_string()))?
            .build()
            .map_err(|e| {
                A11yError::Unavailable(format!("접근성 버스에 연결할 수 없습니다: {e}"))
            })?;
        Ok(AtSpiBackend { conn })
    }

    fn call<T, B>(
        &self,
        dest: &str,
        path: &str,
        iface: &str,
        method: &str,
        body: &B,
    ) -> Result<T>
    where
        T: serde::de::DeserializeOwned + Type,
        B: serde::Serialize + Type,
    {
        let reply = self
            .conn
            .call_method(Some(dest), path, Some(iface), method, body)
            .map_err(|e| A11yError::Backend(format!("{iface}.{method} 호출 실패: {e}")))?;
        reply
            .body()
            .deserialize()
            .map_err(|e| A11yError::Backend(format!("{iface}.{method} 응답 해석 실패: {e}")))
    }

    fn properties(&self, dest: &str, path: &str, iface: &str) -> HashMap<String, OwnedValue> {
        self.call(dest, path, PROPERTIES, "GetAll", &(iface,))
            .unwrap_or_default()
    }

    fn walk(
        &self,
        dest: &str,
        path: &str,
        app: &str,
        depth: usize,
        budget: &mut usize,
    ) -> Option<ElementNode> {
        if depth > MAX_TREE_DEPTH || *budget == 0 {
            return None;
        }
        *budget -= 1;

        let props = self.properties(dest, path, ACCESSIBLE);
        let name = prop_string(&props, "Name");
        let role_name: String = self
            .call(dest, path, ACCESSIBLE, "GetRoleName", &())
            .unwrap_or_default();
        let states: Vec<u32> = self
            .call(dest, path, ACCESSIBLE, "GetState", &())
            .unwrap_or_default();
        let has_state = |bit: u32| {
            states
                .get((bit / 32) as usize)
                .is_some_and(|word| word & (1u32 << (bit % 32)) != 0)
        };
        // Invisible subtrees are noise; the root/application frame is
        // kept so the tree keeps its shape.
        if depth > 1 && !has_state(STATE_SHOWING) && !has_state(STATE_VISIBLE) {
            // Still walk: some toolkits report showing only on leaves.
            // (Pruning upstream drops non-interactive nodes anyway.)
        }

        let role = map_role(&role_name, has_state(STATE_EDITABLE));
        let bounds = self
            .call::<(i32, i32, i32, i32), _>(dest, path, COMPONENT, "GetExtents", &(COORD_SCREEN,))
            .ok()
            .and_then(|(x, y, w, h)| {
                (w > 0 && h > 0).then_some(Bounds {
                    x,
                    y,
                    width: w as u32,
                    height: h as u32,
                })
            });

        let actions: Vec<(String, String, String)> = self
            .call(dest, path, ACTION, "GetActions", &())
            .unwrap_or_default();
        let action_names: Vec<String> = actions.into_iter().map(|(n, _, _)| n).collect();

        let value = if matches!(role, Role::TextField | Role::TextArea | Role::StaticText) {
            let count: i32 = self
                .properties(dest, path, TEXT)
                .get("CharacterCount")
                .and_then(|v| i32::try_from(v.clone()).ok())
                .unwrap_or(0);
            if count > 0 {
                self.call::<String, _>(dest, path, TEXT, "GetText", &(0i32, count))
                    .ok()
            } else {
                Some(String::new())
            }
        } else {
            None
        };

        let mut node = ElementNode {
            native_id: format!("atspi:{dest}:{path}"),
            role,
            name,
            value,
            bounds,
            enabled: has_state(STATE_ENABLED) || has_state(STATE_SENSITIVE),
            focused: has_state(STATE_FOCUSED),
            checked: has_state(STATE_CHECKABLE).then(|| has_state(STATE_CHECKED)),
            actions: action_names,
            pid: None,
            app: app.to_string(),
            children: Vec::new(),
        };
        if has_state(STATE_READ_ONLY) && matches!(node.role, Role::TextField) {
            node.actions.retain(|a| a != "set_value");
        }

        let children: Vec<ObjectRef> = self
            .call(dest, path, ACCESSIBLE, "GetChildren", &())
            .unwrap_or_default();
        for (child_dest, child_path) in children {
            if *budget == 0 {
                break;
            }
            // A null reference (empty bus name / "/" path) ends a branch.
            if child_dest.is_empty() || child_path.as_str() == "/" {
                continue;
            }
            if let Some(child) =
                self.walk(&child_dest, child_path.as_str(), app, depth + 1, budget)
            {
                node.children.push(child);
            }
        }
        Some(node)
    }

    fn parse_native_id(native_id: &str) -> Result<(String, String)> {
        let rest = native_id.strip_prefix("atspi:").ok_or_else(|| {
            A11yError::StaleRef(format!("알 수 없는 AT-SPI 요소 ID입니다: {native_id}"))
        })?;
        // Bus names contain no ':'; the object path starts at the first '/'.
        let slash = rest.find('/').ok_or_else(|| {
            A11yError::StaleRef(format!("AT-SPI 요소 ID에 경로가 없습니다: {native_id}"))
        })?;
        let (dest, path) = rest.split_at(slash);
        let dest = dest.strip_suffix(':').unwrap_or(dest);
        Ok((dest.to_string(), path.to_string()))
    }
}

fn prop_string(props: &HashMap<String, OwnedValue>, key: &str) -> String {
    props
        .get(key)
        .and_then(|v| String::try_from(v.clone()).ok())
        .unwrap_or_default()
}

fn map_role(role_name: &str, editable: bool) -> Role {
    match role_name {
        "application" => Role::Application,
        "frame" | "window" | "dialog" | "alert" => Role::Window,
        "push button" | "push_button" | "button" => Role::Button,
        "toggle button" | "toggle_button" => Role::Switch,
        "check box" | "check_box" | "check menu item" => Role::Checkbox,
        "radio button" | "radio_button" | "radio menu item" => Role::RadioButton,
        "entry" | "password text" | "password_text" | "spin button" => Role::TextField,
        "text" if editable => Role::TextArea,
        "text" => Role::StaticText,
        "link" => Role::Link,
        "menu item" | "menu_item" | "menu" => Role::MenuItem,
        "page tab" | "page_tab" => Role::Tab,
        "slider" | "scroll bar" => Role::Slider,
        "combo box" | "combo_box" => Role::ComboBox,
        "list item" | "list_item" | "list box" => Role::ListItem,
        "tree item" | "tree_item" | "table cell" => Role::TreeItem,
        "label" | "static" | "paragraph" | "heading" => Role::StaticText,
        "image" | "icon" => Role::Image,
        "panel" | "grouping" | "form" | "section" | "filler" => Role::Group,
        other => Role::Unknown(other.to_string()),
    }
}

impl AccessibilityBackend for AtSpiBackend {
    fn name(&self) -> &'static str {
        "linux-atspi"
    }

    fn permission(&mut self) -> PermissionStatus {
        // Reaching the registry root is the permission check: AT-SPI has
        // no TCC-style grant, the bus either answers or it does not.
        match self.call::<Vec<ObjectRef>, _>(REGISTRY, ROOT_PATH, ACCESSIBLE, "GetChildren", &()) {
            Ok(_) => PermissionStatus::Granted,
            Err(e) => PermissionStatus::Unavailable {
                guidance_ko: format!(
                    "접근성 버스가 응답하지 않습니다. 그래픽 세션에서 접근성을 켜세요 \
                     (gsettings set org.gnome.desktop.interface toolkit-accessibility true). 원인: {e}"
                ),
            },
        }
    }

    fn tree(&mut self, app_filter: Option<&str>) -> Result<Vec<ElementNode>> {
        let apps: Vec<ObjectRef> =
            self.call(REGISTRY, ROOT_PATH, ACCESSIBLE, "GetChildren", &())?;
        let mut budget = MAX_TREE_NODES;
        let mut roots = Vec::new();
        for (dest, path) in apps {
            if dest.is_empty() || path.as_str() == "/" {
                continue;
            }
            let props = self.properties(&dest, path.as_str(), ACCESSIBLE);
            let app_name = prop_string(&props, "Name");
            if let Some(filter) = app_filter {
                if !app_name
                    .to_lowercase()
                    .contains(&filter.to_lowercase())
                {
                    continue;
                }
            }
            if let Some(mut node) = self.walk(&dest, path.as_str(), &app_name, 0, &mut budget) {
                node.app = app_name;
                roots.push(node);
            }
            if budget == 0 {
                break;
            }
        }
        Ok(roots)
    }

    fn perform(&mut self, native_id: &str, action: &ElementAction) -> Result<()> {
        let (dest, path) = Self::parse_native_id(native_id)?;
        match action {
            ElementAction::Press | ElementAction::Toggle => {
                let actions: Vec<(String, String, String)> =
                    self.call(&dest, &path, ACTION, "GetActions", &())?;
                let index = actions
                    .iter()
                    .position(|(name, _, _)| {
                        matches!(
                            name.to_lowercase().as_str(),
                            "click" | "press" | "activate" | "toggle" | "check" | "jump"
                        )
                    })
                    .or_else(|| (!actions.is_empty()).then_some(0))
                    .ok_or_else(|| {
                        A11yError::NotActionable(
                            "이 요소는 AT-SPI 액션을 제공하지 않습니다.".into(),
                        )
                    })?;
                let done: bool =
                    self.call(&dest, &path, ACTION, "DoAction", &(index as i32,))?;
                if done {
                    Ok(())
                } else {
                    Err(A11yError::Backend(
                        "AT-SPI DoAction이 거부됐습니다.".into(),
                    ))
                }
            }
            ElementAction::Focus => {
                let done: bool =
                    self.call(&dest, &path, COMPONENT, "GrabFocus", &())?;
                if done {
                    Ok(())
                } else {
                    Err(A11yError::NotActionable("포커스를 가져오지 못했습니다.".into()))
                }
            }
            ElementAction::SetValue(value) => {
                let done: bool = self.call(
                    &dest,
                    &path,
                    EDITABLE_TEXT,
                    "SetTextContents",
                    &(value.as_str(),),
                )?;
                if done {
                    Ok(())
                } else {
                    Err(A11yError::NotActionable(
                        "텍스트를 설정할 수 없는 요소입니다.".into(),
                    ))
                }
            }
        }
    }
}
