//! Windows UI Automation backend via the `windows` crate COM bindings.
//!
//! Identity is the UIA runtime id (`uia:{ints}`); `perform` re-walks
//! the control-view tree from the desktop root to find that runtime id
//! at call time, so a dead element is an error, not a stale click.
//! Patterns do the acting (Invoke / Toggle / Value / SetFocus) — no
//! synthetic coordinates on this ladder step.
//!
//! Compiled and type-checked for `x86_64-pc-windows-msvc` in this VM;
//! runtime behaviour needs an interactive Windows session. UIA needs
//! no TCC-style grant, but elevated targets require an elevated
//! DOMINION (UIPI) — surfaced as a backend error, not a silent no-op.

use crate::{
    A11yError, AccessibilityBackend, Bounds, ElementAction, ElementNode, PermissionStatus,
    Result, Role, MAX_TREE_DEPTH, MAX_TREE_NODES,
};
use windows::core::{Interface, BSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
    IUIAutomationTogglePattern, IUIAutomationTreeWalker, IUIAutomationValuePattern,
    ToggleState_On, UIA_InvokePatternId, UIA_TogglePatternId, UIA_ValuePatternId,
    UIA_CONTROLTYPE_ID,
};

pub struct UiaBackend {
    automation: IUIAutomation,
}

// COM apartment objects are used only from the owning session thread;
// the session serialises every call.
unsafe impl Send for UiaBackend {}

fn backend_err(context: &str, err: windows::core::Error) -> A11yError {
    A11yError::Backend(format!("{context}: {err}"))
}

impl UiaBackend {
    pub fn new() -> Result<Self> {
        unsafe {
            // S_FALSE (already initialised) is fine; only hard failures
            // matter, and CoCreateInstance below reports them anyway.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| backend_err("UI Automation 객체를 만들 수 없습니다", e))?;
            Ok(UiaBackend { automation })
        }
    }

    fn runtime_id(element: &IUIAutomationElement) -> String {
        unsafe {
            let Ok(array) = element.GetRuntimeId() else {
                return String::new();
            };
            if array.is_null() {
                return String::new();
            }
            // SAFEARRAY of i32; read through the COM helpers.
            let lower = windows::Win32::System::Ole::SafeArrayGetLBound(array, 1).unwrap_or(0);
            let upper = windows::Win32::System::Ole::SafeArrayGetUBound(array, 1).unwrap_or(-1);
            let mut parts = Vec::new();
            for index in lower..=upper {
                let mut value = 0i32;
                if windows::Win32::System::Ole::SafeArrayGetElement(
                    array,
                    &index,
                    &mut value as *mut _ as *mut std::ffi::c_void,
                )
                .is_ok()
                {
                    parts.push(value.to_string());
                }
            }
            let _ = windows::Win32::System::Ole::SafeArrayDestroy(array);
            format!("uia:{}", parts.join("."))
        }
    }

    fn walk(
        &self,
        walker: &IUIAutomationTreeWalker,
        element: &IUIAutomationElement,
        app: &str,
        depth: usize,
        budget: &mut usize,
    ) -> Option<ElementNode> {
        if depth > MAX_TREE_DEPTH || *budget == 0 {
            return None;
        }
        *budget -= 1;
        unsafe {
            let control_type = element.CurrentControlType().unwrap_or(UIA_CONTROLTYPE_ID(0));
            let name = element
                .CurrentName()
                .map(|b| b.to_string())
                .unwrap_or_default();
            let role = map_role(control_type.0);
            let rect = element.CurrentBoundingRectangle().ok();
            let bounds = rect.and_then(|r| {
                let width = (r.right - r.left).max(0) as u32;
                let height = (r.bottom - r.top).max(0) as u32;
                (width > 0 && height > 0).then_some(Bounds {
                    x: r.left,
                    y: r.top,
                    width,
                    height,
                })
            });
            let value = element
                .GetCurrentPattern(UIA_ValuePatternId)
                .ok()
                .and_then(|unknown| unknown.cast::<IUIAutomationValuePattern>().ok())
                .and_then(|pattern| pattern.CurrentValue().ok())
                .map(|b: BSTR| b.to_string());
            let checked = element
                .GetCurrentPattern(UIA_TogglePatternId)
                .ok()
                .and_then(|unknown| unknown.cast::<IUIAutomationTogglePattern>().ok())
                .and_then(|pattern| pattern.CurrentToggleState().ok())
                .map(|state| state == ToggleState_On);
            let mut actions = Vec::new();
            if element.GetCurrentPattern(UIA_InvokePatternId).is_ok() {
                actions.push("invoke".to_string());
            }
            if checked.is_some() {
                actions.push("toggle".to_string());
            }
            if value.is_some() {
                actions.push("set_value".to_string());
            }

            let mut node = ElementNode {
                native_id: Self::runtime_id(element),
                role,
                name,
                value,
                bounds,
                enabled: element
                    .CurrentIsEnabled()
                    .map(|b| b.as_bool())
                    .unwrap_or(true),
                focused: element
                    .CurrentHasKeyboardFocus()
                    .map(|b| b.as_bool())
                    .unwrap_or(false),
                checked,
                actions,
                pid: element.CurrentProcessId().ok().map(|p| p as u32),
                app: app.to_string(),
                children: Vec::new(),
            };

            let mut child = walker.GetFirstChildElement(element).ok();
            while let Some(current) = child {
                if *budget == 0 {
                    break;
                }
                if let Some(child_node) = self.walk(walker, &current, app, depth + 1, budget) {
                    node.children.push(child_node);
                }
                child = walker.GetNextSiblingElement(&current).ok();
            }
            Some(node)
        }
    }

    fn find_by_runtime_id(&self, native_id: &str) -> Result<IUIAutomationElement> {
        unsafe {
            let walker = self
                .automation
                .ControlViewWalker()
                .map_err(|e| backend_err("트리 워커를 만들 수 없습니다", e))?;
            let root = self
                .automation
                .GetRootElement()
                .map_err(|e| backend_err("데스크톱 루트를 읽을 수 없습니다", e))?;
            let mut budget = MAX_TREE_NODES;
            self.search(&walker, &root, native_id, 0, &mut budget)
                .ok_or_else(|| {
                    A11yError::StaleRef(
                        "행동 직전 재해결에서 요소가 사라졌습니다. 다시 스냅샷이 필요합니다."
                            .into(),
                    )
                })
        }
    }

    fn search(
        &self,
        walker: &IUIAutomationTreeWalker,
        element: &IUIAutomationElement,
        native_id: &str,
        depth: usize,
        budget: &mut usize,
    ) -> Option<IUIAutomationElement> {
        if depth > MAX_TREE_DEPTH || *budget == 0 {
            return None;
        }
        *budget -= 1;
        if Self::runtime_id(element) == native_id {
            return Some(element.clone());
        }
        unsafe {
            let mut child = walker.GetFirstChildElement(element).ok();
            while let Some(current) = child {
                if let Some(found) = self.search(walker, &current, native_id, depth + 1, budget)
                {
                    return Some(found);
                }
                if *budget == 0 {
                    return None;
                }
                child = walker.GetNextSiblingElement(&current).ok();
            }
        }
        None
    }
}

#[allow(non_upper_case_globals)]
fn map_role(control_type: i32) -> Role {
    use windows::Win32::UI::Accessibility::{
        UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId, UIA_ComboBoxControlTypeId,
        UIA_DataItemControlTypeId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
        UIA_GroupControlTypeId, UIA_HyperlinkControlTypeId, UIA_ImageControlTypeId,
        UIA_ListItemControlTypeId, UIA_MenuControlTypeId, UIA_MenuItemControlTypeId,
        UIA_PaneControlTypeId, UIA_RadioButtonControlTypeId, UIA_ScrollBarControlTypeId,
        UIA_SliderControlTypeId, UIA_SpinnerControlTypeId, UIA_SplitButtonControlTypeId,
        UIA_TabItemControlTypeId, UIA_TextControlTypeId, UIA_TreeItemControlTypeId,
        UIA_WindowControlTypeId,
    };
    match UIA_CONTROLTYPE_ID(control_type) {
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => Role::Button,
        UIA_CheckBoxControlTypeId => Role::Checkbox,
        UIA_ComboBoxControlTypeId => Role::ComboBox,
        UIA_EditControlTypeId | UIA_SpinnerControlTypeId => Role::TextField,
        UIA_HyperlinkControlTypeId => Role::Link,
        UIA_ImageControlTypeId => Role::Image,
        UIA_ListItemControlTypeId | UIA_DataItemControlTypeId => Role::ListItem,
        UIA_MenuControlTypeId | UIA_MenuItemControlTypeId => Role::MenuItem,
        UIA_RadioButtonControlTypeId => Role::RadioButton,
        UIA_ScrollBarControlTypeId | UIA_SliderControlTypeId => Role::Slider,
        UIA_TabItemControlTypeId => Role::Tab,
        UIA_TextControlTypeId => Role::StaticText,
        UIA_TreeItemControlTypeId => Role::TreeItem,
        UIA_DocumentControlTypeId => Role::TextArea,
        UIA_WindowControlTypeId => Role::Window,
        UIA_GroupControlTypeId | UIA_PaneControlTypeId => Role::Group,
        other => Role::Unknown(format!("uia-control-{}", other.0)),
    }
}

impl AccessibilityBackend for UiaBackend {
    fn name(&self) -> &'static str {
        "windows-uia"
    }

    fn permission(&mut self) -> PermissionStatus {
        // UIA has no grant dialog; reaching the desktop root proves the
        // interactive session. Elevated targets still need elevation.
        unsafe {
            match self.automation.GetRootElement() {
                Ok(_) => PermissionStatus::Granted,
                Err(e) => PermissionStatus::Unavailable {
                    guidance_ko: format!(
                        "대화형 데스크톱 세션에서 실행해야 합니다. 관리자 권한 앱을 조작하려면 \
                         DOMINION도 같은 권한으로 실행하세요. 원인: {e}"
                    ),
                },
            }
        }
    }

    fn tree(&mut self, app_filter: Option<&str>) -> Result<Vec<ElementNode>> {
        unsafe {
            let walker = self
                .automation
                .ControlViewWalker()
                .map_err(|e| backend_err("트리 워커를 만들 수 없습니다", e))?;
            let root = self
                .automation
                .GetRootElement()
                .map_err(|e| backend_err("데스크톱 루트를 읽을 수 없습니다", e))?;
            let mut budget = MAX_TREE_NODES;
            let mut roots = Vec::new();
            // Top-level windows are the applications for filtering.
            let mut child = walker.GetFirstChildElement(&root).ok();
            while let Some(window) = child {
                if budget == 0 {
                    break;
                }
                let app_name = window
                    .CurrentName()
                    .map(|b| b.to_string())
                    .unwrap_or_default();
                let wanted = app_filter.is_none_or(|filter| {
                    app_name.to_lowercase().contains(&filter.to_lowercase())
                });
                if wanted {
                    if let Some(node) = self.walk(&walker, &window, &app_name, 0, &mut budget) {
                        roots.push(node);
                    }
                }
                child = walker.GetNextSiblingElement(&window).ok();
            }
            Ok(roots)
        }
    }

    fn perform(&mut self, native_id: &str, action: &ElementAction) -> Result<()> {
        let element = self.find_by_runtime_id(native_id)?;
        unsafe {
            match action {
                ElementAction::Press => {
                    let pattern = element
                        .GetCurrentPattern(UIA_InvokePatternId)
                        .and_then(|u| u.cast::<IUIAutomationInvokePattern>())
                        .map_err(|_| {
                            A11yError::NotActionable(
                                "이 요소는 Invoke 패턴을 제공하지 않습니다.".into(),
                            )
                        })?;
                    pattern
                        .Invoke()
                        .map_err(|e| backend_err("Invoke 실패", e))
                }
                ElementAction::Toggle => {
                    let pattern = element
                        .GetCurrentPattern(UIA_TogglePatternId)
                        .and_then(|u| u.cast::<IUIAutomationTogglePattern>())
                        .map_err(|_| {
                            A11yError::NotActionable(
                                "이 요소는 Toggle 패턴을 제공하지 않습니다.".into(),
                            )
                        })?;
                    pattern
                        .Toggle()
                        .map_err(|e| backend_err("Toggle 실패", e))
                }
                ElementAction::Focus => element
                    .SetFocus()
                    .map_err(|e| backend_err("SetFocus 실패", e)),
                ElementAction::SetValue(value) => {
                    let pattern = element
                        .GetCurrentPattern(UIA_ValuePatternId)
                        .and_then(|u| u.cast::<IUIAutomationValuePattern>())
                        .map_err(|_| {
                            A11yError::NotActionable(
                                "이 요소는 Value 패턴을 제공하지 않습니다.".into(),
                            )
                        })?;
                    pattern
                        .SetValue(&BSTR::from(value.as_str()))
                        .map_err(|e| backend_err("SetValue 실패", e))
                }
            }
        }
    }
}
