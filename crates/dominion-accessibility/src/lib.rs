//! OS accessibility backend — execution ladder step 3 (blueprint §2.7, §8-1).
//!
//! The decision core (`dominion_algorithms::execution_ladder`) decides
//! *which* ladder step runs; this crate is the real step-3 surface:
//! macOS AXUIElement, Windows UI Automation and Linux AT-SPI behind one
//! [`AccessibilityBackend`] port, plus the Set-of-Marks detector interface
//! for step 4 ([`som`]).
//!
//! Adoption record (2026-12-14 search): vercel-labs/agent-desktop (Rust,
//! Apache-2.0) proves the shape — one `PlatformAdapter`, a ref per
//! actionable element, observe→act→verify — but ships as a separate
//! CLI/FFI process. Vendoring it would put macOS TCC Accessibility
//! attribution on that helper instead of DOMINION itself and add a
//! process boundary the ladder does not need, so the pattern is adopted
//! and the backends are implemented in-process: AT-SPI spoken directly
//! over D-Bus (zbus), AX through direct FFI, UIA through the `windows`
//! crate. OmniParser's icon detector is AGPL, so it stays out of the
//! core; [`som`] accepts detectors by interface and rejects copyleft or
//! unknown licences at registration.
//!
//! Invariants enforced here, not by callers:
//! - Grounder output is an element id ([`ElementRef`]), never coordinates.
//! - A ref is bound to the snapshot generation that minted it. Acting on
//!   it re-snapshots and re-resolves the element *immediately before* the
//!   action; a vanished, disabled or ambiguous target is refused, never
//!   clicked at stale coordinates.
//! - Snapshots handed upward are pruned to interactive elements under a
//!   token cap and diffed against the previous snapshot. Raw tree dumps
//!   never leave this crate.

pub mod som;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
pub mod linux_x11;
#[cfg(target_os = "linux")]
pub mod x11;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "windows")]
pub mod windows;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;

/// Snapshot token budget per ladder step (blueprint §2.7 proposal value,
/// mirrors `execution_ladder::SNAPSHOT_TOKEN_CAP`).
pub const SNAPSHOT_TOKEN_CAP: usize = 4_000;
/// Hard walk limits so a pathological tree cannot hang a snapshot.
pub const MAX_TREE_NODES: usize = 4_000;
pub const MAX_TREE_DEPTH: usize = 40;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Bounds {
    pub fn center(&self) -> (i32, i32) {
        (
            self.x + (self.width / 2) as i32,
            self.y + (self.height / 2) as i32,
        )
    }
    pub fn area(&self) -> u64 {
        self.width as u64 * self.height as u64
    }
    pub fn contains(&self, other: &Bounds) -> bool {
        other.x >= self.x
            && other.y >= self.y
            && other.x + other.width as i32 <= self.x + self.width as i32
            && other.y + other.height as i32 <= self.y + self.height as i32
    }
    /// Intersection-over-union, for Set-of-Marks non-max suppression.
    pub fn iou(&self, other: &Bounds) -> f64 {
        let x1 = self.x.max(other.x);
        let y1 = self.y.max(other.y);
        let x2 = (self.x + self.width as i32).min(other.x + other.width as i32);
        let y2 = (self.y + self.height as i32).min(other.y + other.height as i32);
        if x2 <= x1 || y2 <= y1 {
            return 0.0;
        }
        let inter = (x2 - x1) as f64 * (y2 - y1) as f64;
        let union = self.area() as f64 + other.area() as f64 - inter;
        if union <= 0.0 {
            0.0
        } else {
            inter / union
        }
    }
}

/// Normalised role across AX / UIA / AT-SPI vocabularies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Application,
    Window,
    Button,
    TextField,
    TextArea,
    Checkbox,
    RadioButton,
    Switch,
    Link,
    MenuItem,
    Tab,
    Slider,
    ComboBox,
    ListItem,
    TreeItem,
    StaticText,
    Image,
    Group,
    Unknown(String),
}

impl Role {
    pub fn as_str(&self) -> &str {
        match self {
            Role::Application => "application",
            Role::Window => "window",
            Role::Button => "button",
            Role::TextField => "text_field",
            Role::TextArea => "text_area",
            Role::Checkbox => "checkbox",
            Role::RadioButton => "radio_button",
            Role::Switch => "switch",
            Role::Link => "link",
            Role::MenuItem => "menu_item",
            Role::Tab => "tab",
            Role::Slider => "slider",
            Role::ComboBox => "combo_box",
            Role::ListItem => "list_item",
            Role::TreeItem => "tree_item",
            Role::StaticText => "static_text",
            Role::Image => "image",
            Role::Group => "group",
            Role::Unknown(raw) => raw.as_str(),
        }
    }

    /// Roles an agent may act on. Everything else is context that pruning
    /// drops before the snapshot costs tokens.
    pub fn interactive(&self) -> bool {
        matches!(
            self,
            Role::Button | Role::TextField | Role::TextArea | Role::Checkbox
                | Role::RadioButton | Role::Switch | Role::Link | Role::MenuItem
                | Role::Tab | Role::Slider | Role::ComboBox | Role::ListItem
                | Role::TreeItem
        )
    }
}

/// One node of a platform accessibility tree, normalised. `native_id` is
/// the platform's own address for the element (AT-SPI bus+path, AX
/// pid+child path, UIA runtime id); it is how `perform` re-finds the
/// element, and it never reaches the model — the model sees [`ElementRef`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ElementNode {
    pub native_id: String,
    pub role: Role,
    pub name: String,
    pub value: Option<String>,
    pub bounds: Option<Bounds>,
    pub enabled: bool,
    pub focused: bool,
    pub checked: Option<bool>,
    /// Platform action names the element advertises (e.g. "click",
    /// "AXPress", "invoke"). Empty means "unknown", not "none".
    pub actions: Vec<String>,
    pub pid: Option<u32>,
    pub app: String,
    pub children: Vec<ElementNode>,
}

impl ElementNode {
    pub fn leaf(native_id: impl Into<String>, role: Role, name: impl Into<String>) -> Self {
        ElementNode {
            native_id: native_id.into(),
            role,
            name: name.into(),
            value: None,
            bounds: None,
            enabled: true,
            focused: false,
            checked: None,
            actions: Vec::new(),
            pid: None,
            app: String::new(),
            children: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
pub enum ElementAction {
    Press,
    Toggle,
    Focus,
    SetValue(String),
}

impl ElementAction {
    pub fn as_str(&self) -> &'static str {
        match self {
            ElementAction::Press => "press",
            ElementAction::Toggle => "toggle",
            ElementAction::Focus => "focus",
            ElementAction::SetValue(_) => "set_value",
        }
    }
}

/// Whether the OS will let this process read other apps' trees. On macOS
/// this is the TCC Accessibility grant, attributed to the host process —
/// the reason the backend runs in-process instead of in a helper.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum PermissionStatus {
    Granted,
    Denied { guidance_ko: String },
    Unavailable { guidance_ko: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum A11yError {
    /// No accessibility bus / API on this machine or session.
    Unavailable(String),
    /// The OS refused: permission grant missing (macOS TCC, Linux bus).
    PermissionDenied(String),
    /// The element a ref pointed at is gone or changed identity.
    StaleRef(String),
    /// Several elements match; acting would be a guess.
    Ambiguous(String),
    /// The element exists but cannot take this action now.
    NotActionable(String),
    /// Platform call failed.
    Backend(String),
}

impl fmt::Display for A11yError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            A11yError::Unavailable(m) => write!(f, "접근성 백엔드를 쓸 수 없습니다: {m}"),
            A11yError::PermissionDenied(m) => write!(f, "접근성 권한이 없습니다: {m}"),
            A11yError::StaleRef(m) => write!(f, "요소가 바뀌어 다시 확인해야 합니다: {m}"),
            A11yError::Ambiguous(m) => write!(f, "후보가 여럿이라 하나로 정할 수 없습니다: {m}"),
            A11yError::NotActionable(m) => write!(f, "지금 이 요소에는 그 동작을 할 수 없습니다: {m}"),
            A11yError::Backend(m) => write!(f, "접근성 백엔드 오류: {m}"),
        }
    }
}
impl std::error::Error for A11yError {}

pub type Result<T> = std::result::Result<T, A11yError>;

/// The platform port. Implementations: [`linux::AtSpiBackend`],
/// [`macos::AxBackend`], [`windows::UiaBackend`]. Adding a platform is
/// implementing this trait, not touching call sites.
pub trait AccessibilityBackend: Send {
    fn name(&self) -> &'static str;
    fn permission(&mut self) -> PermissionStatus;
    /// Full normalised tree(s). `app_filter` matches application name
    /// (case-insensitive substring); `None` reads every application.
    /// Implementations must honour [`MAX_TREE_NODES`]/[`MAX_TREE_DEPTH`].
    fn tree(&mut self, app_filter: Option<&str>) -> Result<Vec<ElementNode>>;
    /// Act on the element the platform currently knows as `native_id`.
    /// The platform re-finds it at call time; a dead id is an error.
    fn perform(&mut self, native_id: &str, action: &ElementAction) -> Result<()>;
}

/// Generation-bound element reference — the only handle the model gets.
/// `id` is `g{generation}:e{index}`; the identity behind it (native id +
/// fingerprint) stays in the session so a stale ref can be re-resolved
/// or refused, never blindly reused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementRef {
    pub generation: u64,
    pub id: String,
}

impl ElementRef {
    /// Parse a model-supplied ref id (`g{generation}:e{index}`) back into
    /// a ref. Anything else is refused here so a malformed handle never
    /// reaches re-resolution.
    pub fn parse(id: &str) -> Option<ElementRef> {
        let (generation, index) = id.strip_prefix('g')?.split_once(":e")?;
        let generation: u64 = generation.parse().ok()?;
        let _: usize = index.parse().ok()?;
        Some(ElementRef {
            generation,
            id: id.to_string(),
        })
    }
}

/// Type erasure so callers can hold whichever platform backend
/// [`platform_backend`] assembled behind one session type.
impl AccessibilityBackend for Box<dyn AccessibilityBackend + Send> {
    fn name(&self) -> &'static str {
        (**self).name()
    }
    fn permission(&mut self) -> PermissionStatus {
        (**self).permission()
    }
    fn tree(&mut self, app_filter: Option<&str>) -> Result<Vec<ElementNode>> {
        (**self).tree(app_filter)
    }
    fn perform(&mut self, native_id: &str, action: &ElementAction) -> Result<()> {
        (**self).perform(native_id, action)
    }
}

/// One pruned, model-facing element of a snapshot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SnapshotElement {
    pub element_ref: ElementRef,
    pub role: Role,
    pub name: String,
    pub value: Option<String>,
    pub bounds: Option<Bounds>,
    pub enabled: bool,
    pub focused: bool,
    pub checked: Option<bool>,
    pub app: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotDiff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
}

/// What one snapshot hands upward: pruned interactive elements under the
/// token cap, plus the diff against the previous snapshot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub generation: u64,
    pub backend: String,
    pub elements: Vec<SnapshotElement>,
    pub diff: SnapshotDiff,
    /// Interactive elements dropped by the token cap.
    pub truncated: usize,
    /// All tree nodes walked before pruning.
    pub total_nodes: usize,
    pub estimated_tokens: usize,
}

#[derive(Clone, Debug)]
struct Identity {
    native_id: String,
    role: Role,
    name: String,
    app: String,
    bounds: Option<Bounds>,
}

impl Identity {
    /// Same element after a re-snapshot? Native id is decisive when the
    /// platform keeps it stable; otherwise role+name+app must match and
    /// bounds, when both known, must overlap (a moved twin is ambiguous,
    /// handled by the caller counting matches).
    fn matches(&self, node: &ElementNode) -> bool {
        if !self.native_id.is_empty() && self.native_id == node.native_id {
            return true;
        }
        if self.role != node.role || self.name != node.name || self.app != node.app {
            return false;
        }
        match (self.bounds, node.bounds) {
            (Some(a), Some(b)) => a.iou(&b) > 0.0 || a.center() == b.center(),
            _ => true,
        }
    }
}

fn estimated_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

fn flatten<'a>(roots: &'a [ElementNode], out: &mut Vec<&'a ElementNode>) {
    for node in roots {
        if out.len() >= MAX_TREE_NODES {
            return;
        }
        out.push(node);
        flatten(&node.children, out);
    }
}

/// A grounding session over one backend. Owns the generation counter and
/// the identity table behind every minted ref.
pub struct AccessibilitySession<B: AccessibilityBackend> {
    backend: B,
    generation: u64,
    identities: HashMap<String, Identity>,
    previous: HashMap<String, String>, // identity key -> change fingerprint
    token_cap: usize,
}

impl<B: AccessibilityBackend> AccessibilitySession<B> {
    pub fn new(backend: B) -> Self {
        AccessibilitySession {
            backend,
            generation: 0,
            identities: HashMap::new(),
            previous: HashMap::new(),
            token_cap: SNAPSHOT_TOKEN_CAP,
        }
    }

    pub fn with_token_cap(mut self, cap: usize) -> Self {
        self.token_cap = cap.max(64);
        self
    }

    pub fn backend_name(&self) -> &'static str {
        self.backend.name()
    }

    pub fn permission(&mut self) -> PermissionStatus {
        self.backend.permission()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Take a snapshot: walk the tree, prune to interactive elements
    /// under the token cap, diff against the previous snapshot, and mint
    /// generation-bound refs. Each snapshot is a new generation; refs
    /// from older generations stay resolvable through re-resolution.
    pub fn snapshot(&mut self, app_filter: Option<&str>) -> Result<Snapshot> {
        let roots = self.backend.tree(app_filter)?;
        self.generation += 1;
        let generation = self.generation;

        let mut flat: Vec<&ElementNode> = Vec::new();
        flatten(&roots, &mut flat);
        let total_nodes = flat.len();

        let mut elements: Vec<SnapshotElement> = Vec::new();
        let mut seen_native: Vec<&str> = Vec::new();
        let mut truncated = 0usize;
        let mut used_tokens = 0usize;
        let mut current: HashMap<String, String> = HashMap::new();

        // Interactive roles, plus nodes advertising `press` (the X11
        // window fallback, where the window itself is the element).
        for node in flat.iter().filter(|n| {
            n.role.interactive() || n.actions.iter().any(|a| a == "press")
        }) {
            if seen_native.contains(&node.native_id.as_str()) {
                continue;
            }
            seen_native.push(node.native_id.as_str());
            let cost = estimated_tokens(&node.name)
                + estimated_tokens(node.role.as_str())
                + node.value.as_deref().map(estimated_tokens).unwrap_or(0)
                + 6;
            if used_tokens + cost > self.token_cap {
                truncated += 1;
                continue;
            }
            used_tokens += cost;
            let id = format!("g{generation}:e{}", elements.len());
            let identity = Identity {
                native_id: node.native_id.clone(),
                role: node.role.clone(),
                name: node.name.clone(),
                app: node.app.clone(),
                bounds: node.bounds,
            };
            current.insert(
                identity_key(&identity),
                change_fingerprint(node),
            );
            self.identities.insert(id.clone(), identity);
            elements.push(SnapshotElement {
                element_ref: ElementRef {
                    generation,
                    id,
                },
                role: node.role.clone(),
                name: node.name.clone(),
                value: node.value.clone(),
                bounds: node.bounds,
                enabled: node.enabled,
                focused: node.focused,
                checked: node.checked,
                app: node.app.clone(),
            });
        }

        let diff = SnapshotDiff {
            added: current
                .keys()
                .filter(|k| !self.previous.contains_key(*k))
                .cloned()
                .collect(),
            removed: self
                .previous
                .keys()
                .filter(|k| !current.contains_key(*k))
                .cloned()
                .collect(),
            changed: current
                .iter()
                .filter(|(k, v)| self.previous.get(*k).is_some_and(|old| old != *v))
                .map(|(k, _)| k.clone())
                .collect(),
        };
        self.previous = current;

        Ok(Snapshot {
            generation,
            backend: self.backend.name().to_string(),
            elements,
            diff,
            truncated,
            total_nodes,
            estimated_tokens: used_tokens,
        })
    }

    /// Ground a semantic description ("저장 버튼", role + name) to one
    /// element id from the latest snapshot. Ties are refused: grounding
    /// must never guess between identical candidates.
    pub fn ground(&mut self, snapshot: &Snapshot, query: &str) -> Result<ElementRef> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Err(A11yError::Ambiguous("찾을 요소 설명이 비어 있습니다.".into()));
        }
        let mut scored: Vec<(i32, &SnapshotElement)> = snapshot
            .elements
            .iter()
            .filter_map(|el| {
                let name = el.name.to_lowercase();
                let mut score = 0;
                if name == needle {
                    score += 100;
                } else if name.contains(&needle) || needle.contains(&name) && !name.is_empty() {
                    score += 60;
                }
                if needle.contains(el.role.as_str()) {
                    score += 10;
                }
                // Korean role words the lead agent actually emits.
                if needle.contains(role_word_ko(&el.role)) {
                    score += 10;
                }
                if el.enabled {
                    score += 1;
                }
                (score >= 60).then_some((score, el))
            })
            .collect();
        scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        match scored.as_slice() {
            [] => Err(A11yError::StaleRef(format!(
                "'{query}'에 맞는 요소를 현재 화면에서 찾지 못했습니다."
            ))),
            [(_, only)] => Ok(only.element_ref.clone()),
            [(top, first), (second, _), ..] if top > second => Ok(first.element_ref.clone()),
            [(top, _), ..] => {
                let tied: Vec<&str> = scored
                    .iter()
                    .filter(|(s, _)| s == top)
                    .map(|(_, el)| el.name.as_str())
                    .collect();
                Err(A11yError::Ambiguous(format!(
                    "'{query}' 후보가 {}개로 동점입니다: {}",
                    tied.len(),
                    tied.join(", ")
                )))
            }
        }
    }

    /// Re-resolve a ref against a *fresh* tree, immediately before acting.
    /// Returns the current native id. This is the stale-ref firewall:
    /// generation age alone does not invalidate a ref, but the element
    /// must still exist, be unique and be enabled.
    pub fn re_resolve(&mut self, element_ref: &ElementRef) -> Result<String> {
        let identity = self
            .identities
            .get(&element_ref.id)
            .cloned()
            .ok_or_else(|| {
                A11yError::StaleRef(format!(
                    "{}는 이 세션이 발급한 요소 ID가 아닙니다.",
                    element_ref.id
                ))
            })?;
        let roots = self.backend.tree(None)?;
        let mut flat: Vec<&ElementNode> = Vec::new();
        flatten(&roots, &mut flat);
        let matches: Vec<&&ElementNode> = flat
            .iter()
            .filter(|node| identity.matches(node))
            .collect();
        match matches.as_slice() {
            [] => Err(A11yError::StaleRef(format!(
                "'{}'({}) 요소가 화면에서 사라졌습니다. 다시 스냅샷을 찍어야 합니다.",
                identity.name,
                identity.role.as_str()
            ))),
            [only] => {
                if !only.enabled {
                    return Err(A11yError::NotActionable(format!(
                        "'{}' 요소가 비활성 상태입니다.",
                        only.name
                    )));
                }
                Ok(only.native_id.clone())
            }
            many => Err(A11yError::Ambiguous(format!(
                "'{}'와 일치하는 요소가 {}개라 행동 직전 재해결에 실패했습니다.",
                identity.name,
                many.len()
            ))),
        }
    }

    /// Act on a ref: re-resolve first, then perform. There is no path
    /// from a model-supplied ref to a platform action that skips
    /// re-resolution.
    pub fn act(&mut self, element_ref: &ElementRef, action: &ElementAction) -> Result<()> {
        let native_id = self.re_resolve(element_ref)?;
        self.backend.perform(&native_id, action)
    }
}

fn identity_key(identity: &Identity) -> String {
    if !identity.native_id.is_empty() {
        identity.native_id.clone()
    } else {
        format!(
            "{}:{}:{}",
            identity.app,
            identity.role.as_str(),
            identity.name
        )
    }
}

fn change_fingerprint(node: &ElementNode) -> String {
    format!(
        "{}|{}|{}|{:?}|{:?}",
        node.name,
        node.value.as_deref().unwrap_or(""),
        node.enabled,
        node.checked,
        node.bounds.map(|b| (b.x, b.y, b.width, b.height))
    )
}

fn role_word_ko(role: &Role) -> &'static str {
    match role {
        Role::Button => "버튼",
        Role::TextField | Role::TextArea => "입력",
        Role::Checkbox => "체크박스",
        Role::RadioButton => "라디오",
        Role::Switch => "스위치",
        Role::Link => "링크",
        Role::MenuItem => "메뉴",
        Role::Tab => "탭",
        Role::Slider => "슬라이더",
        Role::ComboBox => "선택",
        Role::ListItem => "항목",
        Role::TreeItem => "항목",
        _ => "\u{0}",
    }
}

/// The backend for this OS, assembled at exactly one point. Linux:
/// AT-SPI first, X11 window tree when the bus is absent.
#[cfg(target_os = "linux")]
pub fn platform_backend() -> Result<Box<dyn AccessibilityBackend + Send>> {
    linux_x11::platform_backend()
}
#[cfg(target_os = "macos")]
pub fn platform_backend() -> Result<Box<dyn AccessibilityBackend + Send>> {
    Ok(Box::new(macos::AxBackend::new()))
}
#[cfg(target_os = "windows")]
pub fn platform_backend() -> Result<Box<dyn AccessibilityBackend + Send>> {
    Ok(Box::new(windows::UiaBackend::new()?))
}
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
pub fn platform_backend() -> Result<Box<dyn AccessibilityBackend + Send>> {
    Err(A11yError::Unavailable("이 운영체제에는 접근성 백엔드가 없습니다.".into()))
}

/// Placeholder type for unsupported platforms so `platform_backend`
/// keeps one signature shape.
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
pub struct UnavailableBackend;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
impl AccessibilityBackend for UnavailableBackend {
    fn name(&self) -> &'static str {
        "unavailable"
    }
    fn permission(&mut self) -> PermissionStatus {
        let guidance_ko = "이 운영체제에는 접근성 백엔드가 없습니다.".into();
        PermissionStatus::Unavailable { guidance_ko }
    }
    fn tree(&mut self, _app_filter: Option<&str>) -> Result<Vec<ElementNode>> {
        Err(A11yError::Unavailable("지원하지 않는 운영체제입니다.".into()))
    }
    fn perform(&mut self, _native_id: &str, _action: &ElementAction) -> Result<()> {
        Err(A11yError::Unavailable("지원하지 않는 운영체제입니다.".into()))
    }
}
