//! Per-application consent for computer control — the DeepSeek
//! Harness parity gate (docs/COMPUTER-USE-BENCHMARK-2026-12-15.md).
//!
//! Only apps the user approved may be manipulated. A decision is
//! either session-only (the unchecked "remember" box) or persisted
//! to a JSON file in the data directory (the checked box), so an
//! approval survives restarts exactly when the user asked it to.
//! Undecided is not allowed: a mutating action against an app with
//! no decision fails with `CONSENT_REQUIRED` and names the app, so
//! the harness can ask the user instead of guessing.
//!
//! Decisions are recorded through the `computer` tool's
//! `consent_decide` action, which itself sits behind the harness
//! approval gate (`computer` is approval-required), or through the
//! MCP server's elicitation flow. There is no path where the model
//! silently grants itself an app unless the operator already
//! auto-approved the whole `computer` tool — that operator choice
//! disables this gate in effect and is documented as such.
//!
//! `DOMINION_COMPUTER_CONSENT=off` disables enforcement entirely
//! (operator escape hatch, e.g. a dedicated automation VM).
//! `DOMINION_COMPUTER_CONSENT_FILE` overrides the store path.

use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny,
}

impl Decision {
    pub fn parse(name: &str) -> Result<Self, String> {
        match name.trim().to_ascii_lowercase().as_str() {
            "allow" | "allowed" | "approve" | "approved" => Ok(Self::Allow),
            "deny" | "denied" | "reject" | "rejected" => Ok(Self::Deny),
            other => Err(format!(
                "알 수 없는 결정: {other} (allow 또는 deny여야 합니다)"
            )),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
        }
    }
}

/// App identity is the name the accessibility tree reports
/// (`메모`, `Firefox`, window class on the X11 fallback). Matching
/// is case-insensitive and whitespace-trimmed; it is deliberately
/// not fuzzy — approving `메모` must not approve `메모장2`.
pub fn normalize_app(app: &str) -> String {
    app.trim().to_lowercase()
}

pub fn enforcement_enabled() -> bool {
    !matches!(
        std::env::var("DOMINION_COMPUTER_CONSENT")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "off" | "0" | "false" | "disabled"
    )
}

/// Store path: explicit override, else beside the database
/// (`DOMINION_DATA`, else `$DOMINION_HOME/runtime`, else `./runtime`
/// — the same resolution `Config::from_env` uses for `data_dir`).
pub fn default_path() -> PathBuf {
    if let Ok(path) = std::env::var("DOMINION_COMPUTER_CONSENT_FILE") {
        if !path.trim().is_empty() {
            return PathBuf::from(path);
        }
    }
    let data_dir = std::env::var("DOMINION_DATA")
        .map(PathBuf::from)
        .ok()
        .or_else(|| {
            std::env::var("DOMINION_HOME")
                .ok()
                .map(|home| PathBuf::from(home).join("runtime"))
        })
        .unwrap_or_else(|| PathBuf::from("runtime"));
    data_dir.join("computer-consent.json")
}

pub struct ConsentStore {
    path: PathBuf,
    /// Unremembered decisions live only here, for this process.
    session: Mutex<HashMap<String, Decision>>,
}

impl ConsentStore {
    pub fn new(path: PathBuf) -> Self {
        ConsentStore {
            path,
            session: Mutex::new(HashMap::new()),
        }
    }

    /// The process-wide store, so a session decision made by one
    /// tool call governs the next.
    pub fn shared() -> &'static ConsentStore {
        static SHARED: OnceLock<ConsentStore> = OnceLock::new();
        SHARED.get_or_init(|| ConsentStore::new(default_path()))
    }

    fn persisted(&self) -> Map<String, Value> {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return Map::new();
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            // A corrupt store must fail closed, not open: unreadable
            // means no persisted approvals, and the error surfaces
            // on the next decide() write.
            return Map::new();
        };
        value["decisions"].as_object().cloned().unwrap_or_default()
    }

    pub fn decision(&self, app: &str) -> Option<Decision> {
        let key = normalize_app(app);
        if let Ok(session) = self.session.lock() {
            if let Some(decision) = session.get(&key) {
                return Some(*decision);
            }
        }
        let persisted = self.persisted();
        Decision::parse(persisted.get(&key)?["decision"].as_str()?).ok()
    }

    /// Record a decision. `remember` persists it to disk (atomic
    /// replace); without it the decision is session-only and also
    /// shadows any persisted one for this process.
    pub fn decide(&self, app: &str, decision: Decision, remember: bool) -> Result<Value, String> {
        let key = normalize_app(app);
        if key.is_empty() {
            return Err("승인 대상 앱 이름이 필요합니다.".into());
        }
        if remember {
            let mut decisions = self.persisted();
            decisions.insert(
                key.clone(),
                json!({
                    "decision": decision.as_str(),
                    "app": app.trim(),
                    "updatedAt": chrono::Utc::now().to_rfc3339(),
                }),
            );
            if let Some(parent) = self.path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| format!("승인 저장 폴더를 만들 수 없습니다: {error}"))?;
            }
            let body = serde_json::to_string_pretty(&json!({
                "version": 1,
                "decisions": decisions,
            }))
            .map_err(|error| error.to_string())?;
            let tmp = self.path.with_extension("json.tmp");
            std::fs::write(&tmp, body)
                .and_then(|()| std::fs::rename(&tmp, &self.path))
                .map_err(|error| format!("승인 결정을 저장할 수 없습니다: {error}"))?;
            if let Ok(mut session) = self.session.lock() {
                session.remove(&key);
            }
        } else if let Ok(mut session) = self.session.lock() {
            session.insert(key.clone(), decision);
        }
        Ok(json!({
            "ok": true,
            "app": app.trim(),
            "decision": decision.as_str(),
            "remembered": remember,
            "store": self.path.display().to_string(),
        }))
    }

    /// Forget a decision everywhere (session and persisted).
    pub fn revoke(&self, app: &str) -> Result<Value, String> {
        let key = normalize_app(app);
        if let Ok(mut session) = self.session.lock() {
            session.remove(&key);
        }
        let mut decisions = self.persisted();
        let removed = decisions.remove(&key).is_some();
        if removed {
            let body = serde_json::to_string_pretty(&json!({
                "version": 1,
                "decisions": decisions,
            }))
            .map_err(|error| error.to_string())?;
            let tmp = self.path.with_extension("json.tmp");
            std::fs::write(&tmp, body)
                .and_then(|()| std::fs::rename(&tmp, &self.path))
                .map_err(|error| format!("승인 결정을 지울 수 없습니다: {error}"))?;
        }
        Ok(json!({"ok": true, "app": app.trim(), "revoked": removed}))
    }

    pub fn status(&self) -> Value {
        let persisted: Vec<Value> = self
            .persisted()
            .iter()
            .map(|(key, entry)| {
                json!({
                    "app": entry["app"].as_str().unwrap_or(key),
                    "decision": entry["decision"],
                    "remembered": true,
                    "updatedAt": entry["updatedAt"],
                })
            })
            .collect();
        let session: Vec<Value> = self
            .session
            .lock()
            .map(|map| {
                map.iter()
                    .map(|(app, decision)| {
                        json!({"app": app, "decision": decision.as_str(), "remembered": false})
                    })
                    .collect()
            })
            .unwrap_or_default();
        json!({
            "ok": true,
            "enforcement": if enforcement_enabled() { "enforce" } else { "off" },
            "store": self.path.display().to_string(),
            "persisted": persisted,
            "session": session,
        })
    }

    /// The gate itself. `app` is the resolved target application;
    /// `None` means the caller could not identify which app a
    /// mutating action would hit, which is refused rather than
    /// waved through — "승인한 앱만 조작" is meaningless if the
    /// target can stay anonymous.
    pub fn guard(&self, action: &str, app: Option<&str>) -> Result<(), String> {
        if !enforcement_enabled() {
            return Ok(());
        }
        let Some(app) = app.map(str::trim).filter(|name| !name.is_empty()) else {
            return Err(format!(
                "CONSENT_REQUIRED: '{action}' 조작 대상 앱을 알 수 없습니다. \
                 snapshot으로 요소를 확인해 ref로 조작하거나, app 인자로 대상 앱을 지정하세요. \
                 승인한 앱만 조작할 수 있습니다."
            ));
        };
        match self.decision(app) {
            Some(Decision::Allow) => Ok(()),
            Some(Decision::Deny) => Err(format!(
                "CONSENT_DENIED: '{app}' 앱은 사용자가 조작을 거부한 앱입니다. \
                 consent_decide로 결정을 바꾸기 전에는 조작할 수 없습니다."
            )),
            None => Err(format!(
                "CONSENT_REQUIRED: '{app}' 앱은 아직 승인되지 않았습니다. \
                 사용자에게 승인을 묻고 consent_decide(app=\"{app}\", decision=\"allow\", \
                 remember=결정 저장 여부)로 기록한 뒤 다시 시도하세요."
            )),
        }
    }
}

/// Resolve a mutating action's target app and run the gate. The
/// ref-resolved app (from the snapshot that minted the ref) wins
/// over the caller-declared `app`; a disagreement is refused, so
/// declaring an approved app cannot launder a click into another
/// app's element. Coordinate-only actions have no ref, so the
/// declared app is the target — declaration-based, documented as
/// a gap against window-at-point verification.
pub fn guard_action(
    store: &ConsentStore,
    action: &str,
    declared_app: Option<&str>,
    ref_app: Option<String>,
) -> Result<(), String> {
    if let (Some(declared), Some(resolved)) = (declared_app, ref_app.as_deref()) {
        if normalize_app(declared) != normalize_app(resolved) {
            return Err(format!(
                "CONSENT_REQUIRED: 선언한 앱 '{declared}'과 요소가 속한 앱 '{resolved}'이 다릅니다."
            ));
        }
    }
    let target = ref_app.as_deref().or(declared_app);
    store.guard(action, target)
}

/// `consent_decide` / `consent_revoke` argument handling, shared
/// by the tool surface and the MCP server.
pub fn handle_consent_action(
    store: &ConsentStore,
    action: &str,
    args: &Value,
) -> Result<Value, String> {
    let app = args["app"]
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or("app 인자가 필요합니다.")?;
    match action {
        "consent_decide" => {
            let decision = Decision::parse(args["decision"].as_str().unwrap_or(""))?;
            store.decide(app, decision, args["remember"].as_bool().unwrap_or(false))
        }
        "consent_revoke" => store.revoke(app),
        other => Err(format!("알 수 없는 동작: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(tag: &str) -> (ConsentStore, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "dominion-consent-test-{}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        (ConsentStore::new(dir.join("computer-consent.json")), dir)
    }

    #[test]
    fn undecided_and_denied_apps_are_blocked_allowed_apps_pass() {
        let (store, dir) = temp_store("gate");
        let error = store.guard("click", Some("메모")).unwrap_err();
        assert!(error.contains("CONSENT_REQUIRED"), "{error}");
        assert!(error.contains("메모"), "{error}");
        store.decide("메모", Decision::Deny, false).unwrap();
        let error = store.guard("click", Some("메모")).unwrap_err();
        assert!(error.contains("CONSENT_DENIED"), "{error}");
        store.decide("메모", Decision::Allow, false).unwrap();
        store.guard("click", Some("메모")).unwrap();
        // Anonymous target is refused, never waved through.
        assert!(store.guard("click", None).is_err());
        assert!(store.guard("type", Some("  ")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn remembered_decision_persists_session_decision_does_not() {
        let (store, dir) = temp_store("persist");
        let path = dir.join("computer-consent.json");
        store.decide("Firefox", Decision::Allow, true).unwrap();
        store.decide("메모", Decision::Allow, false).unwrap();
        // A fresh store over the same file sees only the remembered one.
        let reopened = ConsentStore::new(path);
        assert_eq!(reopened.decision("firefox"), Some(Decision::Allow));
        assert_eq!(reopened.decision("메모"), None);
        // Session decision shadows the persisted one in-process.
        store.decide("Firefox", Decision::Deny, false).unwrap();
        assert_eq!(store.decision("Firefox"), Some(Decision::Deny));
        assert_eq!(reopened.decision("Firefox"), Some(Decision::Allow));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn revoke_forgets_everywhere_and_matching_is_not_fuzzy() {
        let (store, dir) = temp_store("revoke");
        store.decide("메모", Decision::Allow, true).unwrap();
        assert_eq!(store.decision("메모장2"), None);
        assert_eq!(store.decision(" 메모 "), Some(Decision::Allow));
        let result = store.revoke("메모").unwrap();
        assert_eq!(result["revoked"], true);
        assert_eq!(store.decision("메모"), None);
        let status = store.status();
        assert_eq!(status["persisted"].as_array().unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_store_fails_closed() {
        let (store, dir) = temp_store("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("computer-consent.json"), "{not json").unwrap();
        assert_eq!(store.decision("메모"), None);
        assert!(store.guard("click", Some("메모")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
