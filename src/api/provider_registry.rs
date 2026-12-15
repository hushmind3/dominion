//! Single registry for provider presets, OpenCode import targets and
//! free-model rules. The data lives in `assets/provider-registry.json`,
//! shared verbatim with the web UI (`providerPresets.ts` imports the same
//! file), so a provider fact exists exactly once. Every entry carries a
//! `source` and `expiresAt`: an expired free rule degrades to "unknown",
//! never a guessed FREE.
//!
//! Remote replacement: [`parse_registry`] validates any registry document
//! and [`install_registry`] swaps it in atomically. Fetching that document
//! from a hub is deliberately not wired yet (no hub URL is decided); the
//! built-in copy is the fallback until then.

use serde::Deserialize;
use std::collections::HashSet;
use std::sync::{Arc, OnceLock, RwLock};

const BUILTIN: &str = include_str!("../../assets/provider-registry.json");

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderRegistry {
    pub version: u32,
    pub updated_at: String,
    pub expires_at: String,
    #[serde(default)]
    pub source: String,
    pub providers: Vec<ProviderEntry>,
    pub free_rules: Vec<FreeRule>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub name_key: Option<String>,
    pub base_url: String,
    pub kind: String,
    #[serde(default)]
    pub local: bool,
    pub category: String,
    #[serde(default)]
    pub free: Option<bool>,
    #[serde(default)]
    pub integration: Option<String>,
    #[serde(default)]
    pub auth: Option<String>,
    #[serde(default)]
    pub data_class: Option<String>,
    /// Shown in the preset picker. Import-only targets set this to false.
    #[serde(default = "default_true")]
    pub preset: bool,
    #[serde(default)]
    pub opencode_ids: Vec<String>,
    /// Local runtime whose standard port is always free (Ollama, LM Studio).
    #[serde(default)]
    pub free_local_runtime: bool,
    pub source: String,
    pub expires_at: String,
}

fn default_true() -> bool {
    true
}

/// One host's free/paid classification. `unlisted` decides models that are
/// in neither list: `"paid"` (z.ai: only the flash list is free) or
/// `"unknown"` (Groq/Cloudflare: never guess).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeRule {
    pub id: String,
    pub host_contains: Vec<String>,
    #[serde(default)]
    pub path_contains: Option<String>,
    #[serde(default)]
    pub model_prefix: Option<String>,
    #[serde(default)]
    pub whole_host_free: bool,
    #[serde(default)]
    pub free_models: Vec<String>,
    #[serde(default)]
    pub paid_only_models: Vec<String>,
    #[serde(default = "default_unlisted")]
    pub unlisted: String,
    /// Models the provider omits from /models but still serves; the picker
    /// injects them so free options are visible.
    #[serde(default)]
    pub inject_missing: bool,
    /// Documented anonymous limit, e.g. OVHcloud's 2/minute. The preset UI
    /// and the gateway error message both read this one value.
    #[serde(default)]
    pub requests_per_minute: Option<u64>,
    pub source_free: String,
    #[serde(default)]
    pub source_paid: Option<String>,
    #[serde(default)]
    pub source_unknown: Option<String>,
    #[serde(default)]
    pub source_prefix_mismatch: Option<String>,
    pub source: String,
    pub expires_at: String,
}

fn default_unlisted() -> String {
    "unknown".into()
}

fn valid_date(value: &str) -> bool {
    chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
}

/// Parse and validate a registry document (built-in or remotely fetched).
/// Rejects anything that could silently mislabel a provider: duplicate
/// ids, missing provenance, malformed expiry, a model listed as both
/// free and paid-only.
pub fn parse_registry(text: &str) -> Result<ProviderRegistry, String> {
    let registry: ProviderRegistry =
        serde_json::from_str(text).map_err(|err| format!("provider registry parse: {err}"))?;
    if registry.version != 1 {
        return Err(format!("provider registry version {} unsupported", registry.version));
    }
    if registry.providers.is_empty() || registry.free_rules.is_empty() {
        return Err("provider registry must list providers and free rules".into());
    }
    if !valid_date(&registry.expires_at) || !valid_date(&registry.updated_at) {
        return Err("provider registry updatedAt/expiresAt must be YYYY-MM-DD".into());
    }
    if registry.source.trim().is_empty() {
        return Err("provider registry needs a source".into());
    }
    let mut ids = HashSet::new();
    let mut opencode_ids = HashSet::new();
    for provider in &registry.providers {
        if !ids.insert(provider.id.as_str()) {
            return Err(format!("duplicate provider id {}", provider.id));
        }
        if !(provider.base_url.starts_with("https://")
            || provider.base_url.starts_with("http://127.0.0.1"))
        {
            return Err(format!("provider {} baseUrl must be https or loopback", provider.id));
        }
        if provider.source.trim().is_empty() || !valid_date(&provider.expires_at) {
            return Err(format!("provider {} needs source and expiresAt", provider.id));
        }
        // Fields the web preset picker renders are validated here so a
        // remotely replaced registry cannot smuggle unknown enum values.
        if !matches!(provider.category.as_str(), "free" | "cloud" | "local")
            || provider
                .auth
                .as_deref()
                .is_some_and(|auth| !matches!(auth, "key" | "none"))
            || provider.data_class.as_deref().is_some_and(|class| {
                !matches!(class, "local-only" | "zdr" | "no-train" | "any")
            })
            || provider
                .integration
                .as_deref()
                .is_some_and(|name| !matches!(name, "freellmapi" | "opencode-go"))
            || provider.free == Some(true) && provider.category == "local"
            || provider.local != (provider.category == "local")
            || provider.local && !provider.base_url.starts_with("http://127.0.0.1")
            || provider.name_key.as_deref().is_some_and(|key| key.trim().is_empty())
        {
            return Err(format!("provider {} has an unknown preset field value", provider.id));
        }
        for opencode_id in &provider.opencode_ids {
            if !opencode_ids.insert(opencode_id.as_str()) {
                return Err(format!("duplicate opencode id {opencode_id}"));
            }
        }
    }
    let mut rule_ids = HashSet::new();
    for rule in &registry.free_rules {
        if !rule_ids.insert(rule.id.as_str()) {
            return Err(format!("duplicate free rule id {}", rule.id));
        }
        if rule.host_contains.is_empty()
            || rule.source.trim().is_empty()
            || !valid_date(&rule.expires_at)
        {
            return Err(format!("free rule {} needs host, source and expiresAt", rule.id));
        }
        if !matches!(rule.unlisted.as_str(), "paid" | "unknown") {
            return Err(format!("free rule {} unlisted must be paid|unknown", rule.id));
        }
        if rule
            .free_models
            .iter()
            .any(|model| rule.paid_only_models.contains(model))
        {
            return Err(format!("free rule {} lists a model as free and paid", rule.id));
        }
    }
    Ok(registry)
}

fn builtin() -> Arc<ProviderRegistry> {
    static BUILTIN_REGISTRY: OnceLock<Arc<ProviderRegistry>> = OnceLock::new();
    BUILTIN_REGISTRY
        .get_or_init(|| {
            Arc::new(parse_registry(BUILTIN).expect("built-in provider registry is valid"))
        })
        .clone()
}

fn installed() -> &'static RwLock<Option<Arc<ProviderRegistry>>> {
    static INSTALLED: OnceLock<RwLock<Option<Arc<ProviderRegistry>>>> = OnceLock::new();
    INSTALLED.get_or_init(|| RwLock::new(None))
}

/// The active registry: a remotely installed replacement when present,
/// otherwise the built-in copy.
pub fn registry() -> Arc<ProviderRegistry> {
    installed()
        .read()
        .ok()
        .and_then(|slot| slot.clone())
        .unwrap_or_else(builtin)
}

/// Atomically replace the active registry with a validated document.
/// A rejected document leaves the previous registry untouched. This is
/// the remote-replacement entry point; the hub fetch that will call it
/// is not wired yet, so non-test builds see it as unused.
#[allow(dead_code)]
pub fn install_registry(text: &str) -> Result<(), String> {
    let parsed = Arc::new(parse_registry(text)?);
    let mut slot = installed()
        .write()
        .map_err(|_| "provider registry lock poisoned".to_string())?;
    *slot = Some(parsed);
    Ok(())
}

pub fn today() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

impl ProviderRegistry {
    fn rule_matches<'a>(&'a self, base: &str) -> Option<&'a FreeRule> {
        self.free_rules.iter().find(|rule| {
            rule.host_contains.iter().any(|host| base.contains(host.as_str()))
                && rule
                    .path_contains
                    .as_deref()
                    .is_none_or(|path| base.contains(path))
        })
    }

    /// Free/paid verdict from the registry alone. `None` (outer) means no
    /// rule covers this host and the caller falls through to provider
    /// metadata/pricing. An expired rule yields `(None, "<id>-expired")`:
    /// stale free claims become "unknown", never a guessed FREE.
    pub fn free_verdict(
        &self,
        base: &str,
        model_id: &str,
        today: &str,
    ) -> Option<(Option<bool>, String)> {
        let rule = self.rule_matches(base)?;
        if today > rule.expires_at.as_str() {
            return Some((None, format!("{}-expired", rule.id)));
        }
        if let Some(prefix) = &rule.model_prefix {
            if !model_id.starts_with(prefix.as_str()) {
                let label = rule
                    .source_prefix_mismatch
                    .clone()
                    .unwrap_or_else(|| rule.id.clone());
                return Some((Some(false), label));
            }
        }
        if rule.whole_host_free || rule.free_models.iter().any(|model| model == model_id) {
            return Some((Some(true), rule.source_free.clone()));
        }
        if rule.paid_only_models.iter().any(|model| model == model_id) {
            let label = rule.source_paid.clone().unwrap_or_else(|| rule.id.clone());
            return Some((Some(false), label));
        }
        match rule.unlisted.as_str() {
            "paid" => {
                let label = rule.source_paid.clone().unwrap_or_else(|| rule.id.clone());
                Some((Some(false), label))
            }
            _ => {
                let label = rule
                    .source_unknown
                    .clone()
                    .unwrap_or_else(|| rule.id.clone());
                Some((None, label))
            }
        }
    }

    /// Free models to inject into the picker for hosts whose /models
    /// endpoint omits them. Empty once the rule expires.
    pub fn inject_missing_models(&self, base: &str, today: &str) -> Vec<(String, String)> {
        let Some(rule) = self.rule_matches(base) else {
            return Vec::new();
        };
        if !rule.inject_missing || today > rule.expires_at.as_str() {
            return Vec::new();
        }
        rule.free_models
            .iter()
            .map(|model| (model.clone(), rule.source_free.clone()))
            .collect()
    }

    /// Local runtimes on their standard ports are free. Any other
    /// localhost proxy may front a paid provider, so it is not.
    pub fn is_local_free_runtime(&self, kind: &str, base: &str) -> bool {
        if kind == "ollama" {
            return true;
        }
        self.providers
            .iter()
            .filter(|provider| provider.free_local_runtime)
            .any(|provider| {
                // Match on the standard port from the registry baseUrl.
                provider
                    .base_url
                    .rsplit(':')
                    .next()
                    .and_then(|tail| tail.split('/').next())
                    .is_some_and(|port| base.contains(&format!(":{port}")))
            })
    }

    pub fn opencode_target(&self, opencode_id: &str) -> Option<&ProviderEntry> {
        self.providers
            .iter()
            .find(|provider| provider.opencode_ids.iter().any(|id| id == opencode_id))
    }

    /// The tightest documented anonymous free-tier limit in the registry
    /// (OVHcloud's 2/minute today). Preset UI and gateway messaging read
    /// this same value instead of hardcoding their own copy.
    pub fn tight_free_requests_per_minute(&self) -> Option<u64> {
        self.free_rules
            .iter()
            .filter_map(|rule| rule.requests_per_minute)
            .filter(|rpm| *rpm > 0)
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_registry_covers_presets_imports_and_free_lists() {
        let registry = registry();
        assert_eq!(registry.providers.len(), 34);
        assert_eq!(registry.providers.iter().filter(|p| p.preset).count(), 32);
        assert_eq!(registry.free_rules.len(), 5);
        let listed: Vec<usize> = registry
            .free_rules
            .iter()
            .map(|rule| rule.free_models.len() + rule.paid_only_models.len())
            .collect();
        assert_eq!(listed, vec![3, 0, 4, 11, 0]);
        assert_eq!(
            registry.free_rules.iter().filter(|r| r.whole_host_free).count(),
            2
        );
        assert_eq!(registry.tight_free_requests_per_minute(), Some(2));
        for id in ["openai", "google", "gemini", "zai", "z-ai", "moonshotai", "alibaba"] {
            assert!(registry.opencode_target(id).is_some(), "{id}");
        }
        assert!(registry.opencode_target("unknown-provider").is_none());
        assert!(registry
            .providers
            .iter()
            .all(|p| !p.source.is_empty() && valid_date(&p.expires_at)));
    }

    #[test]
    fn expired_free_rule_degrades_to_unknown() {
        let registry = registry();
        let (free, source) = registry
            .free_verdict("https://api.z.ai/api/paas/v4", "glm-4.7-flash", "2027-03-16")
            .unwrap();
        assert_eq!(free, None);
        assert_eq!(source, "z.ai-free-list-expired");
        assert!(registry
            .inject_missing_models("https://api.z.ai/api/paas/v4", "2027-03-16")
            .is_empty());
        let (free, _) = registry
            .free_verdict("https://api.z.ai/api/paas/v4", "glm-4.7-flash", "2026-12-15")
            .unwrap();
        assert_eq!(free, Some(true));
    }

    #[test]
    fn parse_rejects_duplicates_and_missing_provenance() {
        assert!(parse_registry("{}").is_err());
        let mut doc: serde_json::Value = serde_json::from_str(BUILTIN).unwrap();
        doc["providers"][1]["id"] = doc["providers"][0]["id"].clone();
        assert!(parse_registry(&doc.to_string()).is_err());
        let mut doc: serde_json::Value = serde_json::from_str(BUILTIN).unwrap();
        doc["freeRules"][0]["source"] = serde_json::json!("");
        assert!(parse_registry(&doc.to_string()).is_err());
        // A rejected install leaves the active registry untouched.
        assert!(install_registry("not json").is_err());
        assert_eq!(registry().providers.len(), 34);
    }
}
