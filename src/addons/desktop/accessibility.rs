//! OS accessibility execution path for the `computer` tool — ladder
//! step 3, tried before raw coordinates (step 5).
//!
//! One process-wide session holds the generation-bound ref table, so a
//! ref minted by `snapshot` stays resolvable by a later `click`/`type`
//! call. The session is assembled lazily from
//! `dominion_accessibility::platform_backend()`; a failed assembly
//! (no AT-SPI bus, TCC not granted yet) is not cached, so granting
//! permission later works without a restart. Every act re-resolves
//! the ref against a fresh tree inside the session — there is no path
//! from a model-supplied ref to a platform action that skips that.

use dominion_accessibility::{
    platform_backend, AccessibilityBackend, AccessibilitySession, ElementAction, ElementRef,
    PermissionStatus,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

type BoxedBackend = Box<dyn AccessibilityBackend + Send>;
type Session = AccessibilitySession<BoxedBackend>;
type Factory = Box<dyn Fn() -> Result<BoxedBackend, String> + Send + Sync>;

/// The accessibility port the desktop layer depends on. The factory is
/// the single assembly point: production wires `platform_backend`,
/// tests wire a scripted backend.
pub struct AccessibilityPort {
    factory: Factory,
    session: Mutex<Option<Session>>,
    /// ref → owning app, from the latest snapshot. The consent
    /// gate resolves a ref-addressed action's target app from
    /// here; a ref the snapshot never minted resolves to `None`
    /// and the gate refuses it as anonymous.
    ref_apps: Mutex<HashMap<String, String>>,
}

impl AccessibilityPort {
    pub fn new(factory: Factory) -> Self {
        AccessibilityPort {
            factory,
            session: Mutex::new(None),
            ref_apps: Mutex::new(HashMap::new()),
        }
    }

    /// Production port over this OS's backend.
    pub fn platform() -> Self {
        AccessibilityPort::new(Box::new(|| {
            platform_backend().map_err(|error| error.to_string())
        }))
    }

    /// The process-wide port, so refs survive across tool calls.
    pub fn shared() -> Arc<AccessibilityPort> {
        static SHARED: OnceLock<Arc<AccessibilityPort>> = OnceLock::new();
        Arc::clone(SHARED.get_or_init(|| Arc::new(AccessibilityPort::platform())))
    }

    fn with_session<T>(
        &self,
        run: impl FnOnce(&mut Session) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut slot = self
            .session
            .lock()
            .map_err(|_| "접근성 세션이 중단된 상태입니다.".to_string())?;
        if slot.is_none() {
            *slot = Some(AccessibilitySession::new((self.factory)()?));
        }
        run(slot.as_mut().expect("session just assembled"))
    }

    /// Backend name + permission verdict; assembly failure is reported,
    /// never hidden behind a fake ok.
    pub fn status(&self) -> Value {
        match self.with_session(|session| {
            let (permission, guidance) = match session.permission() {
                PermissionStatus::Granted => ("granted", Value::Null),
                PermissionStatus::Denied { guidance_ko } => {
                    ("denied", Value::String(guidance_ko))
                }
                PermissionStatus::Unavailable { guidance_ko } => {
                    ("unavailable", Value::String(guidance_ko))
                }
            };
            Ok(json!({
                "backend": session.backend_name(),
                "permission": permission,
                "guidanceKo": guidance,
            }))
        }) {
            Ok(status) => status,
            Err(error) => json!({
                "backend": Value::Null,
                "permission": "unavailable",
                "guidanceKo": error,
            }),
        }
    }

    /// Pruned interactive-element snapshot with generation-bound refs.
    /// Diff is counts only: identity keys behind it are native ids,
    /// which never reach the model.
    pub fn snapshot(&self, app_filter: Option<&str>) -> Result<Value, String> {
        self.with_session(|session| {
            let snapshot = session
                .snapshot(app_filter)
                .map_err(|error| error.to_string())?;
            if let Ok(mut ref_apps) = self.ref_apps.lock() {
                for element in &snapshot.elements {
                    ref_apps.insert(element.element_ref.id.clone(), element.app.clone());
                }
            }
            Ok(json!({
                "ok": true,
                "via": "accessibility",
                "ladderStep": "os_accessibility",
                "backend": snapshot.backend,
                "generation": snapshot.generation,
                "elements": snapshot.elements.iter().map(|element| json!({
                    "ref": element.element_ref.id,
                    "role": element.role.as_str(),
                    "name": element.name,
                    "value": element.value,
                    "bounds": element.bounds.map(|b| json!({
                        "x": b.x, "y": b.y, "width": b.width, "height": b.height,
                    })),
                    "enabled": element.enabled,
                    "focused": element.focused,
                    "checked": element.checked,
                    "app": element.app,
                })).collect::<Vec<_>>(),
                "truncated": snapshot.truncated,
                "totalNodes": snapshot.total_nodes,
                "estimatedTokens": snapshot.estimated_tokens,
                "diff": {
                    "added": snapshot.diff.added.len(),
                    "removed": snapshot.diff.removed.len(),
                    "changed": snapshot.diff.changed.len(),
                },
            }))
        })
    }

    /// Owning app of a snapshot ref, for the consent gate.
    pub fn app_for_ref(&self, element_ref: &str) -> Option<String> {
        self.ref_apps
            .lock()
            .ok()?
            .get(element_ref)
            .cloned()
            .filter(|app| !app.trim().is_empty())
    }

    /// Act on an element addressed by snapshot ref, or by label grounded
    /// against a fresh snapshot when no ref was supplied. Ambiguous or
    /// vanished targets are errors — the caller decides whether a
    /// coordinate fallback was also supplied.
    pub fn act(
        &self,
        element_ref: Option<&str>,
        label: Option<&str>,
        action: &ElementAction,
    ) -> Result<Value, String> {
        self.with_session(|session| {
            let reference = match element_ref {
                Some(id) => ElementRef::parse(id).ok_or_else(|| {
                    format!("요소 ref 형식이 잘못됐습니다: {id} (snapshot이 발급한 g<세대>:e<번호> 형식이어야 합니다)")
                })?,
                None => {
                    let query = label.unwrap_or_default();
                    let snapshot = session
                        .snapshot(None)
                        .map_err(|error| error.to_string())?;
                    session
                        .ground(&snapshot, query)
                        .map_err(|error| error.to_string())?
                }
            };
            session
                .act(&reference, action)
                .map_err(|error| error.to_string())?;
            Ok(json!({
                "ok": true,
                "via": "accessibility",
                "ladderStep": "os_accessibility",
                "backend": session.backend_name(),
                "ref": reference.id,
                "elementAction": action.as_str(),
            }))
        })
    }
}
