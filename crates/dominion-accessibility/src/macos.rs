//! macOS AX backend: direct `AXUIElement` FFI against
//! ApplicationServices/CoreFoundation — no wrapper crate, so the TCC
//! Accessibility grant is attributed to the DOMINION process itself
//! (the failure mode of helper-process designs like a vendored CLI).
//!
//! Element identity is `ax:{pid}:{child-index path}`. AX elements have
//! no durable cross-snapshot id, so `perform` re-walks the path from
//! the application element at call time and the session layer above
//! re-resolves role+name before that; a path that no longer lands on a
//! matching element is refused there, not here.
//!
//! Compiled and type-checked for `aarch64-apple-darwin` in this VM;
//! runtime behaviour needs a Mac with the Accessibility grant.

#![allow(non_camel_case_types)]

use crate::{
    A11yError, AccessibilityBackend, Bounds, ElementAction, ElementNode, PermissionStatus,
    Result, Role, MAX_TREE_DEPTH, MAX_TREE_NODES,
};
use std::ffi::{c_char, c_void, CString};

type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;
type CFArrayRef = *const c_void;
type AXUIElementRef = *const c_void;
type AXError = i32;
type Boolean = u8;

const K_AX_ERROR_SUCCESS: AXError = 0;
const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
// AXValueType
const K_AX_VALUE_CG_POINT: u32 = 1;
const K_AX_VALUE_CG_SIZE: u32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGPoint {
    x: f64,
    y: f64,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGSize {
    width: f64,
    height: f64,
}

#[link(name = "ApplicationServices", kind = "framework")]
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> Boolean;
    fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
    fn AXUIElementCopyAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: *mut CFTypeRef,
    ) -> AXError;
    fn AXUIElementCopyActionNames(
        element: AXUIElementRef,
        names: *mut CFArrayRef,
    ) -> AXError;
    fn AXUIElementPerformAction(element: AXUIElementRef, action: CFStringRef) -> AXError;
    fn AXUIElementSetAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: CFTypeRef,
    ) -> AXError;
    fn AXValueGetValue(value: CFTypeRef, value_type: u32, out: *mut c_void) -> Boolean;

    fn CFStringCreateWithCString(
        alloc: CFTypeRef,
        c_str: *const c_char,
        encoding: u32,
    ) -> CFStringRef;
    fn CFStringGetCString(
        string: CFStringRef,
        buffer: *mut c_char,
        buffer_size: isize,
        encoding: u32,
    ) -> Boolean;
    fn CFStringGetLength(string: CFStringRef) -> isize;
    fn CFArrayGetCount(array: CFArrayRef) -> isize;
    fn CFArrayGetValueAtIndex(array: CFArrayRef, index: isize) -> CFTypeRef;
    fn CFBooleanGetValue(boolean: CFTypeRef) -> Boolean;
    fn CFGetTypeID(value: CFTypeRef) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFRelease(value: CFTypeRef);

    // libproc: enumerate pids without NSWorkspace/Objective-C.
    fn proc_listpids(kind: u32, type_info: u32, buffer: *mut c_void, buffer_size: i32) -> i32;
    fn proc_name(pid: i32, buffer: *mut c_void, buffer_size: u32) -> i32;
}

const PROC_ALL_PIDS: u32 = 1;

/// RAII for CF objects we own (Create/Copy rule).
struct Owned(CFTypeRef);
impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

fn cf_string(text: &str) -> Owned {
    let c = CString::new(text).unwrap_or_default();
    Owned(unsafe {
        CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), K_CF_STRING_ENCODING_UTF8)
    })
}

fn string_from_cf(value: CFTypeRef) -> Option<String> {
    if value.is_null() || unsafe { CFGetTypeID(value) } != unsafe { CFStringGetTypeID() } {
        return None;
    }
    let len = unsafe { CFStringGetLength(value) };
    let capacity = (len as usize) * 4 + 1;
    let mut buffer = vec![0u8; capacity];
    let ok = unsafe {
        CFStringGetCString(
            value,
            buffer.as_mut_ptr() as *mut c_char,
            capacity as isize,
            K_CF_STRING_ENCODING_UTF8,
        )
    };
    if ok == 0 {
        return None;
    }
    let end = buffer.iter().position(|b| *b == 0).unwrap_or(buffer.len());
    Some(String::from_utf8_lossy(&buffer[..end]).into_owned())
}

fn bool_from_cf(value: CFTypeRef) -> Option<bool> {
    if value.is_null() || unsafe { CFGetTypeID(value) } != unsafe { CFBooleanGetTypeID() } {
        return None;
    }
    Some(unsafe { CFBooleanGetValue(value) } != 0)
}

fn attribute(element: AXUIElementRef, name: &str) -> Option<Owned> {
    let attr = cf_string(name);
    let mut value: CFTypeRef = std::ptr::null();
    let err = unsafe { AXUIElementCopyAttributeValue(element, attr.0, &mut value) };
    if err != K_AX_ERROR_SUCCESS || value.is_null() {
        None
    } else {
        Some(Owned(value))
    }
}

fn attribute_string(element: AXUIElementRef, name: &str) -> Option<String> {
    attribute(element, name).and_then(|v| string_from_cf(v.0))
}

fn attribute_bool(element: AXUIElementRef, name: &str) -> Option<bool> {
    attribute(element, name).and_then(|v| bool_from_cf(v.0))
}

fn children(element: AXUIElementRef) -> Vec<Owned> {
    let Some(array) = attribute(element, "AXChildren") else {
        return Vec::new();
    };
    if unsafe { CFGetTypeID(array.0) } != unsafe { CFArrayGetTypeID() } {
        return Vec::new();
    }
    let count = unsafe { CFArrayGetCount(array.0) };
    let mut out = Vec::new();
    for i in 0..count {
        let child = unsafe { CFArrayGetValueAtIndex(array.0, i) };
        if !child.is_null() {
            // AXChildren elements are owned by the array; retain by
            // copying through the attribute path is not available, so
            // keep the array alive via a leaked retain count bump using
            // CFRetain semantics: we instead clone the reference and
            // forget the wrapper, balancing with the array's lifetime
            // for the duration of the walk. To stay sound we retain.
            unsafe { cf_retain(child) };
            out.push(Owned(child));
        }
    }
    out
}

extern "C" {
    fn CFRetain(value: CFTypeRef) -> CFTypeRef;
}
unsafe fn cf_retain(value: CFTypeRef) {
    CFRetain(value);
}

fn bounds_of(element: AXUIElementRef) -> Option<Bounds> {
    let position = attribute(element, "AXPosition")?;
    let size = attribute(element, "AXSize")?;
    let mut point = CGPoint::default();
    let mut extent = CGSize::default();
    let ok_point = unsafe {
        AXValueGetValue(
            position.0,
            K_AX_VALUE_CG_POINT,
            &mut point as *mut _ as *mut c_void,
        )
    };
    let ok_size = unsafe {
        AXValueGetValue(size.0, K_AX_VALUE_CG_SIZE, &mut extent as *mut _ as *mut c_void)
    };
    if ok_point == 0 || ok_size == 0 || extent.width <= 0.0 || extent.height <= 0.0 {
        return None;
    }
    Some(Bounds {
        x: point.x as i32,
        y: point.y as i32,
        width: extent.width as u32,
        height: extent.height as u32,
    })
}

fn action_names(element: AXUIElementRef) -> Vec<String> {
    let mut array: CFArrayRef = std::ptr::null();
    let err = unsafe { AXUIElementCopyActionNames(element, &mut array) };
    if err != K_AX_ERROR_SUCCESS || array.is_null() {
        return Vec::new();
    }
    let owned = Owned(array);
    let count = unsafe { CFArrayGetCount(owned.0) };
    (0..count)
        .filter_map(|i| string_from_cf(unsafe { CFArrayGetValueAtIndex(owned.0, i) }))
        .collect()
}

fn map_role(ax_role: &str, subrole: &str) -> Role {
    match (ax_role, subrole) {
        ("AXApplication", _) => Role::Application,
        ("AXWindow" | "AXSheet" | "AXDialog", _) => Role::Window,
        ("AXButton", "AXSwitch") => Role::Switch,
        ("AXButton" | "AXPopUpButton" | "AXMenuButton", _) => Role::Button,
        ("AXCheckBox", _) => Role::Checkbox,
        ("AXRadioButton", _) => Role::RadioButton,
        ("AXTextField" | "AXSecureTextField" | "AXComboBox", _) => Role::TextField,
        ("AXTextArea", _) => Role::TextArea,
        ("AXLink", _) => Role::Link,
        ("AXMenuItem" | "AXMenu" | "AXMenuBarItem", _) => Role::MenuItem,
        ("AXTab" | "AXRadioGroup", _) => Role::Tab,
        ("AXSlider" | "AXValueIndicator", _) => Role::Slider,
        ("AXList" | "AXRow" | "AXCell", _) => Role::ListItem,
        ("AXOutline" | "AXDisclosureTriangle", _) => Role::TreeItem,
        ("AXStaticText", _) => Role::StaticText,
        ("AXImage", _) => Role::Image,
        ("AXGroup" | "AXScrollArea" | "AXSplitGroup" | "AXToolbar", _) => Role::Group,
        (other, _) => Role::Unknown(other.to_string()),
    }
}

pub struct AxBackend;

impl AxBackend {
    pub fn new() -> Self {
        AxBackend
    }

    fn trusted(&self) -> bool {
        unsafe { AXIsProcessTrusted() != 0 }
    }

    fn require_trusted(&self) -> Result<()> {
        if self.trusted() {
            Ok(())
        } else {
            Err(A11yError::PermissionDenied(
                "시스템 설정 > 개인정보 보호 및 보안 > 손쉬운 사용에서 DOMINION을 허용해야 합니다."
                    .into(),
            ))
        }
    }

    fn application_pids(&self) -> Vec<(i32, String)> {
        let bytes = unsafe { proc_listpids(PROC_ALL_PIDS, 0, std::ptr::null_mut(), 0) };
        if bytes <= 0 {
            return Vec::new();
        }
        let mut pids = vec![0i32; (bytes as usize) / 4 + 64];
        let written = unsafe {
            proc_listpids(
                PROC_ALL_PIDS,
                0,
                pids.as_mut_ptr() as *mut c_void,
                (pids.len() * 4) as i32,
            )
        };
        if written <= 0 {
            return Vec::new();
        }
        pids.truncate((written as usize) / 4);
        pids.into_iter()
            .filter(|pid| *pid > 0)
            .filter_map(|pid| {
                let mut buffer = vec![0u8; 256];
                let len = unsafe {
                    proc_name(pid, buffer.as_mut_ptr() as *mut c_void, buffer.len() as u32)
                };
                if len <= 0 {
                    return None;
                }
                let name = String::from_utf8_lossy(&buffer[..len as usize]).into_owned();
                Some((pid, name))
            })
            .collect()
    }

    fn walk(
        &self,
        element: AXUIElementRef,
        pid: i32,
        app: &str,
        path: &str,
        depth: usize,
        budget: &mut usize,
    ) -> Option<ElementNode> {
        if depth > MAX_TREE_DEPTH || *budget == 0 {
            return None;
        }
        *budget -= 1;
        let ax_role = attribute_string(element, "AXRole").unwrap_or_default();
        let subrole = attribute_string(element, "AXSubrole").unwrap_or_default();
        let role = map_role(&ax_role, &subrole);
        let name = attribute_string(element, "AXTitle")
            .filter(|t| !t.is_empty())
            .or_else(|| attribute_string(element, "AXDescription"))
            .or_else(|| attribute_string(element, "AXValue").filter(|_| role == Role::StaticText))
            .unwrap_or_default();
        let value = if matches!(role, Role::TextField | Role::TextArea | Role::StaticText) {
            attribute_string(element, "AXValue")
        } else {
            None
        };
        let mut node = ElementNode {
            native_id: format!("ax:{pid}:{path}"),
            role,
            name,
            value,
            bounds: bounds_of(element),
            enabled: attribute_bool(element, "AXEnabled").unwrap_or(true),
            focused: attribute_bool(element, "AXFocused").unwrap_or(false),
            checked: attribute_string(element, "AXValue")
                .and_then(|v| match v.as_str() {
                    "1" => Some(true),
                    "0" => Some(false),
                    _ => None,
                })
                .filter(|_| {
                    matches!(
                        map_role(&ax_role, &subrole),
                        Role::Checkbox | Role::RadioButton | Role::Switch
                    )
                }),
            actions: action_names(element),
            pid: Some(pid as u32),
            app: app.to_string(),
            children: Vec::new(),
        };
        for (index, child) in children(element).iter().enumerate() {
            if *budget == 0 {
                break;
            }
            let child_path = if path.is_empty() {
                index.to_string()
            } else {
                format!("{path}.{index}")
            };
            if let Some(child_node) =
                self.walk(child.0, pid, app, &child_path, depth + 1, budget)
            {
                node.children.push(child_node);
            }
        }
        Some(node)
    }

    fn resolve_path(&self, native_id: &str) -> Result<Owned> {
        let rest = native_id.strip_prefix("ax:").ok_or_else(|| {
            A11yError::StaleRef(format!("알 수 없는 AX 요소 ID입니다: {native_id}"))
        })?;
        let (pid_text, path) = rest
            .split_once(':')
            .ok_or_else(|| A11yError::StaleRef(format!("AX 요소 ID 형식이 잘못됐습니다: {native_id}")))?;
        let pid: i32 = pid_text
            .parse()
            .map_err(|_| A11yError::StaleRef(format!("AX 요소 ID의 pid가 잘못됐습니다: {native_id}")))?;
        let mut current = Owned(unsafe { AXUIElementCreateApplication(pid) });
        if current.0.is_null() {
            return Err(A11yError::StaleRef(format!(
                "pid {pid} 앱의 접근성 요소를 만들 수 없습니다."
            )));
        }
        if path.is_empty() {
            return Ok(current);
        }
        for segment in path.split('.') {
            let index: usize = segment.parse().map_err(|_| {
                A11yError::StaleRef(format!("AX 요소 경로가 잘못됐습니다: {native_id}"))
            })?;
            let kids = children(current.0);
            let next = kids.into_iter().nth(index).ok_or_else(|| {
                A11yError::StaleRef(
                    "행동 직전 재해결에서 요소 경로가 사라졌습니다. 다시 스냅샷이 필요합니다."
                        .into(),
                )
            })?;
            current = next;
        }
        Ok(current)
    }
}

impl Default for AxBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl AccessibilityBackend for AxBackend {
    fn name(&self) -> &'static str {
        "macos-ax"
    }

    fn permission(&mut self) -> PermissionStatus {
        if self.trusted() {
            PermissionStatus::Granted
        } else {
            PermissionStatus::Denied {
                guidance_ko:
                    "시스템 설정 > 개인정보 보호 및 보안 > 손쉬운 사용에서 DOMINION을 허용하세요. \
                     권한은 DOMINION 프로세스에 귀속됩니다."
                        .into(),
            }
        }
    }

    fn tree(&mut self, app_filter: Option<&str>) -> Result<Vec<ElementNode>> {
        self.require_trusted()?;
        let mut budget = MAX_TREE_NODES;
        let mut roots = Vec::new();
        for (pid, proc_name) in self.application_pids() {
            if budget == 0 {
                break;
            }
            let app_element = Owned(unsafe { AXUIElementCreateApplication(pid) });
            if app_element.0.is_null() {
                continue;
            }
            // Only GUI apps publish windows; daemons return none and are
            // skipped without walking their (empty) trees.
            let windows = attribute(app_element.0, "AXWindows");
            let has_windows = windows
                .as_ref()
                .is_some_and(|w| unsafe { CFArrayGetCount(w.0) } > 0);
            if !has_windows {
                continue;
            }
            let app_name = attribute_string(app_element.0, "AXTitle")
                .filter(|t| !t.is_empty())
                .unwrap_or(proc_name);
            if let Some(filter) = app_filter {
                if !app_name.to_lowercase().contains(&filter.to_lowercase()) {
                    continue;
                }
            }
            if let Some(node) = self.walk(app_element.0, pid, &app_name, "", 0, &mut budget) {
                roots.push(node);
            }
        }
        Ok(roots)
    }

    fn perform(&mut self, native_id: &str, action: &ElementAction) -> Result<()> {
        self.require_trusted()?;
        let element = self.resolve_path(native_id)?;
        let err = match action {
            ElementAction::Press | ElementAction::Toggle => {
                let press = cf_string("AXPress");
                unsafe { AXUIElementPerformAction(element.0, press.0) }
            }
            ElementAction::Focus => {
                let attr = cf_string("AXFocused");
                // kCFBooleanTrue is a CFBoolean singleton; obtain it via
                // a known attribute round-trip is fragile, so use the
                // exported constant through dlsym-free linkage:
                unsafe {
                    AXUIElementSetAttributeValue(element.0, attr.0, cf_boolean_true())
                }
            }
            ElementAction::SetValue(value) => {
                let attr = cf_string("AXValue");
                let text = cf_string(value);
                unsafe { AXUIElementSetAttributeValue(element.0, attr.0, text.0) }
            }
        };
        if err == K_AX_ERROR_SUCCESS {
            Ok(())
        } else {
            Err(A11yError::Backend(format!(
                "AX 동작이 거부됐습니다(AXError {err}). 요소가 바뀌었을 수 있어 재스냅샷이 필요합니다."
            )))
        }
    }
}

extern "C" {
    static kCFBooleanTrue: CFTypeRef;
}
unsafe fn cf_boolean_true() -> CFTypeRef {
    kCFBooleanTrue
}
