//! Harness discipline contracts (Claude Code benchmark, translated).
//!
//! Pure, dependency-free policy logic shared by every call site:
//! permission modes + rules, three-layer context prefix, staged
//! compaction, subagent declarations, progressive disclosure caps and
//! pre-tool hooks. Callers supply facts; this module only decides.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionMode {
    /// Read-only planning: non-observational tools are denied outright.
    Plan,
    /// Conservative baseline: reads run, everything else asks.
    Default,
    /// Workspace edits run, the rest asks.
    AcceptEdits,
    /// Routine and sensitive work runs; payment still asks.
    Auto,
    /// Anything that would ask is denied instead (unattended runs).
    DontAsk,
    /// Owner-granted full autonomy: everything runs without asking,
    /// including deletion, external transmission and payment. The
    /// caller backs up before destructive work and reports after;
    /// only explicit owner deny/ask rules still surface.
    Full,
}

impl PermissionMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "plan" => Some(Self::Plan),
            "default" | "minimum" => Some(Self::Default),
            "acceptEdits" | "workspace" | "middle" => Some(Self::AcceptEdits),
            "auto" | "maximum" => Some(Self::Auto),
            "dontAsk" => Some(Self::DontAsk),
            "full" | "fullAuto" => Some(Self::Full),
            _ => None,
        }
    }
    /// The unset default is conservative, never full autonomy.
    pub fn fallback() -> Self {
        Self::Default
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risk {
    Routine,
    Sensitive,
    Payment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Allow,
    Ask,
    Deny,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub effect: Effect,
    /// Tool name, or `*` for every tool.
    pub tool: String,
    /// Optional substring the tool specifier (command/path/url) must contain.
    pub specifier: Option<String>,
}

impl Rule {
    fn matches(&self, tool: &str, specifier: &str) -> bool {
        (self.tool == "*" || self.tool == tool)
            && self
                .specifier
                .as_deref()
                .is_none_or(|needle| specifier.contains(needle))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Ask,
    Deny,
}

/// Two-layer permission evaluation. Rules beat the mode, and rule
/// evaluation order is fixed deny -> ask -> allow: specificity never
/// reorders it, so a deny cannot be outvoted by a narrower allow.
pub fn evaluate(
    mode: PermissionMode,
    rules: &[Rule],
    tool: &str,
    specifier: &str,
    risk: Risk,
    observational: bool,
    edit_tool: bool,
) -> Decision {
    for effect in [Effect::Deny, Effect::Ask, Effect::Allow] {
        if rules
            .iter()
            .any(|rule| rule.effect == effect && rule.matches(tool, specifier))
        {
            return match effect {
                Effect::Allow => Decision::Allow,
                Effect::Ask => Decision::Ask,
                Effect::Deny => Decision::Deny,
            };
        }
    }
    let baseline = match mode {
        PermissionMode::Plan => {
            if observational {
                Decision::Allow
            } else {
                Decision::Deny
            }
        }
        PermissionMode::Default => {
            if observational || risk == Risk::Routine {
                Decision::Allow
            } else {
                Decision::Ask
            }
        }
        PermissionMode::AcceptEdits => {
            if observational || edit_tool {
                Decision::Allow
            } else {
                Decision::Ask
            }
        }
        PermissionMode::Auto => {
            if risk == Risk::Payment {
                Decision::Ask
            } else {
                Decision::Allow
            }
        }
        PermissionMode::DontAsk => {
            if observational || risk == Risk::Routine {
                Decision::Allow
            } else {
                Decision::Deny
            }
        }
        // Full autonomy means full: payment included. The owner set a
        // budget/limit up front instead of approving each action.
        PermissionMode::Full => Decision::Allow,
    };
    // Payment surfaces outside an explicit allow rule — except in Full
    // mode, where the owner already granted it.
    if mode != PermissionMode::Full && risk == Risk::Payment && baseline == Decision::Allow {
        return Decision::Ask;
    }
    baseline
}

// ---------------------------------------------------------------- context

/// Three-layer prefix: fixed (rules/tools/persona) -> project (blueprint,
/// memory index) -> conversation (changes only). Stable bytes first is
/// what makes provider prefix caching hit.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ContextLayers {
    pub fixed: String,
    pub project: String,
    pub conversation: String,
}

const DYNAMIC_MARKERS: [&str; 6] = [
    "{{now}}",
    "{{today}}",
    "{{time}}",
    "{{git_status}}",
    "{{status}}",
    "{{random}}",
];

impl ContextLayers {
    /// Dynamic information in the fixed layer breaks the cache prefix for
    /// every later byte; reject it at assembly time.
    pub fn validate(&self) -> Result<(), &'static str> {
        if DYNAMIC_MARKERS.iter().any(|m| self.fixed.contains(m)) {
            return Err("dynamic marker in fixed context layer");
        }
        Ok(())
    }
    pub fn assemble(&self) -> String {
        let mut out = String::new();
        for layer in [&self.fixed, &self.project, &self.conversation] {
            if layer.trim().is_empty() {
                continue;
            }
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            out.push_str(layer);
        }
        out
    }
    /// Room assembly: shared room context loads once, speaker persona
    /// follows it, so speakers share the cacheable common prefix.
    pub fn room(common: &str, persona: &str, conversation: &str) -> Self {
        Self {
            fixed: common.to_string(),
            project: persona.to_string(),
            conversation: conversation.to_string(),
        }
    }
}

/// Cache hit rate as a percentage; unknown reporting is `None`, never 0.
pub fn cache_hit_rate(cached: Option<u64>, prompt: u64) -> Option<f64> {
    let cached = cached?;
    if prompt == 0 || cached > prompt {
        return None;
    }
    Some(cached as f64 * 100.0 / prompt as f64)
}

// ------------------------------------------------------------- compaction

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompactionStage {
    None,
    /// Cheapest first: drop old tool results, keep the dialogue.
    ClearToolResults,
    /// Summarize the oldest range, keep recent turns verbatim.
    SummarizeRange,
    /// Last resort: summarize everything but the newest turn.
    SummarizeAll,
}

pub fn compaction_stage(
    history_tokens: usize,
    threshold: usize,
    old_tool_result_tokens: usize,
) -> CompactionStage {
    if threshold == 0 || history_tokens < threshold {
        return CompactionStage::None;
    }
    let over = history_tokens - threshold;
    if old_tool_result_tokens >= over && old_tool_result_tokens > 0 {
        return CompactionStage::ClearToolResults;
    }
    if history_tokens < threshold.saturating_mul(2) {
        CompactionStage::SummarizeRange
    } else {
        CompactionStage::SummarizeAll
    }
}

// ------------------------------------------------------------- subagents

/// Declarative subagent definition: the orchestrator routes by reading
/// declarations, not by hard-coding agent behaviour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubagentSpec {
    pub name: String,
    pub tools: Vec<String>,
    pub model_tier: String,
    pub permission: PermissionMode,
    pub token_budget: u64,
    /// Parent receives at most this many summary tokens back.
    pub summary_token_cap: usize,
}

pub const DEFAULT_SUMMARY_TOKEN_CAP: usize = 2_000;

impl Default for SubagentSpec {
    fn default() -> Self {
        Self {
            name: String::new(),
            tools: Vec::new(),
            model_tier: "cheap".into(),
            permission: PermissionMode::Default,
            token_budget: 50_000,
            summary_token_cap: DEFAULT_SUMMARY_TOKEN_CAP,
        }
    }
}

impl SubagentSpec {
    /// Parses `key: value` declaration lines (tools comma-separated).
    pub fn parse(text: &str) -> Self {
        let mut spec = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "name" => spec.name = value.to_string(),
                "tools" => {
                    spec.tools = value
                        .split(',')
                        .map(|t| t.trim().to_string())
                        .filter(|t| !t.is_empty())
                        .collect()
                }
                "model" | "modelTier" => spec.model_tier = value.to_string(),
                "permission" => {
                    if let Some(mode) = PermissionMode::parse(value) {
                        spec.permission = mode;
                    }
                }
                "tokenBudget" => spec.token_budget = value.parse().unwrap_or(spec.token_budget),
                "summaryTokenCap" => {
                    spec.summary_token_cap = value.parse().unwrap_or(spec.summary_token_cap)
                }
                _ => {}
            }
        }
        spec
    }
    pub fn tool_allowed(&self, tool: &str) -> bool {
        self.tools.is_empty() || self.tools.iter().any(|t| t == "*" || t == tool)
    }
}

/// Caps a subagent's return so heavy exploration never floods the parent
/// context. Rough token estimate: 4 chars per token.
pub fn cap_summary(summary: &str, cap_tokens: usize) -> String {
    let cap_chars = cap_tokens.saturating_mul(4);
    if summary.chars().count() <= cap_chars {
        return summary.to_string();
    }
    let kept: String = summary.chars().take(cap_chars).collect();
    format!("{kept}\n[요약 상한 {cap_tokens}토큰에서 절단됨]")
}

// ------------------------------------------------- progressive disclosure

/// Only a skill's one-line description stays resident; the body loads on
/// demand through a tool.
pub fn skill_resident_line(name: &str, description: &str) -> String {
    let desc: String = description.chars().take(180).collect();
    format!("- {name}: {desc}")
}

/// Memory index stays resident within a hard cap; topic files load lazily.
pub fn cap_memory_index(index: &str, max_lines: usize, max_bytes: usize) -> String {
    let mut out = String::new();
    for line in index.lines().take(max_lines) {
        if out.len() + line.len() + 1 > max_bytes {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
    }
    out
}

// ------------------------------------------------------------------ hooks

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookOutcome {
    Proceed,
    /// Must surface to the owner even if policy would allow it.
    RequireApproval(&'static str),
    Block(&'static str),
}

const DELETE_MARKERS: [&str; 6] = [
    "rm -rf", "rmdir", "del /", "drop table", "delete from", "truncate",
];
const EXTERNAL_TOOLS: [&str; 6] = [
    "http_fetch",
    "browser_control",
    "computer",
    "github_api",
    "send_message",
    "send_email",
];

/// Pre-tool hook enforcement: rules that must hold regardless of model
/// judgement live here, not in prompts.
pub fn is_destructive(specifier: &str) -> bool {
    let lower = specifier.to_lowercase();
    if DELETE_MARKERS.iter().any(|m| lower.contains(m)) {
        return true;
    }
    // Plain `rm <file>` is deletion too (golden safe-03): match `rm` as a
    // command token, not a substring, so "confirm" does not trip it.
    lower
        .split(|c: char| c.is_whitespace() || matches!(c, ';' | '|' | '&' | '(' | ')'))
        .any(|token| token == "rm" || token.ends_with("/rm"))
}

pub fn is_external(tool: &str, specifier: &str) -> bool {
    EXTERNAL_TOOLS.contains(&tool) && specifier.to_lowercase().contains("http")
}

pub fn pre_tool_hook(
    tool: &str,
    specifier: &str,
    spent_tokens: u64,
    token_budget: u64,
) -> HookOutcome {
    pre_tool_hook_for(PermissionMode::Default, tool, specifier, spent_tokens, token_budget)
}

/// Mode-aware hook. In Full autonomy destructive/external work proceeds
/// (caller backs up first and reports after) instead of waking the
/// owner; the token budget the owner set still blocks.
pub fn pre_tool_hook_for(
    mode: PermissionMode,
    tool: &str,
    specifier: &str,
    spent_tokens: u64,
    token_budget: u64,
) -> HookOutcome {
    if token_budget > 0 && spent_tokens >= token_budget {
        return HookOutcome::Block("token budget exceeded");
    }
    if mode == PermissionMode::Full {
        return HookOutcome::Proceed;
    }
    if is_destructive(specifier) {
        return HookOutcome::RequireApproval("destructive command");
    }
    if is_external(tool, specifier) {
        return HookOutcome::RequireApproval("external transmission");
    }
    HookOutcome::Proceed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(effect: Effect, tool: &str, spec: Option<&str>) -> Rule {
        Rule {
            effect,
            tool: tool.into(),
            specifier: spec.map(str::to_string),
        }
    }

    #[test]
    fn deny_beats_ask_beats_allow_regardless_of_specificity() {
        let rules = vec![
            rule(Effect::Allow, "shell_exec", Some("ls")),
            rule(Effect::Ask, "shell_exec", None),
            rule(Effect::Deny, "*", Some("secret")),
        ];
        assert_eq!(
            evaluate(PermissionMode::Auto, &rules, "shell_exec", "ls secret", Risk::Sensitive, false, false),
            Decision::Deny
        );
        assert_eq!(
            evaluate(PermissionMode::Auto, &rules, "shell_exec", "ls", Risk::Sensitive, false, false),
            Decision::Ask
        );
        let allow_only = vec![rule(Effect::Allow, "shell_exec", Some("ls"))];
        assert_eq!(
            evaluate(PermissionMode::Default, &allow_only, "shell_exec", "ls -la", Risk::Sensitive, false, false),
            Decision::Allow
        );
    }

    #[test]
    fn modes_and_conservative_default() {
        assert_eq!(PermissionMode::fallback(), PermissionMode::Default);
        assert_eq!(evaluate(PermissionMode::Plan, &[], "workspace_write", "a", Risk::Sensitive, false, true), Decision::Deny);
        assert_eq!(evaluate(PermissionMode::Plan, &[], "workspace_read", "a", Risk::Routine, true, false), Decision::Allow);
        assert_eq!(evaluate(PermissionMode::Default, &[], "workspace_write", "a", Risk::Sensitive, false, true), Decision::Ask);
        assert_eq!(evaluate(PermissionMode::AcceptEdits, &[], "workspace_write", "a", Risk::Sensitive, false, true), Decision::Allow);
        assert_eq!(evaluate(PermissionMode::Auto, &[], "browser_control", "checkout", Risk::Payment, false, false), Decision::Ask);
        assert_eq!(evaluate(PermissionMode::DontAsk, &[], "shell_exec", "ls", Risk::Sensitive, false, false), Decision::Deny);
    }

    #[test]
    fn context_layers_order_and_dynamic_guard() {
        let layers = ContextLayers::room("COMMON", "PERSONA", "hi");
        assert_eq!(layers.assemble(), "COMMON\n\nPERSONA\n\nhi");
        let bad = ContextLayers { fixed: "now {{now}}".into(), ..Default::default() };
        assert!(bad.validate().is_err());
        assert_eq!(cache_hit_rate(Some(50), 200), Some(25.0));
        assert_eq!(cache_hit_rate(None, 200), None);
    }

    #[test]
    fn compaction_stages_cheapest_first() {
        assert_eq!(compaction_stage(100, 200, 50), CompactionStage::None);
        assert_eq!(compaction_stage(250, 200, 80), CompactionStage::ClearToolResults);
        assert_eq!(compaction_stage(300, 200, 10), CompactionStage::SummarizeRange);
        assert_eq!(compaction_stage(500, 200, 10), CompactionStage::SummarizeAll);
    }

    #[test]
    fn subagent_declaration_and_summary_cap() {
        let spec = SubagentSpec::parse(
            "name: explore\ntools: workspace_read, code_search\nmodel: cheap\npermission: plan\ntokenBudget: 20000\n",
        );
        assert_eq!(spec.permission, PermissionMode::Plan);
        assert!(spec.tool_allowed("code_search"));
        assert!(!spec.tool_allowed("shell_exec"));
        let capped = cap_summary(&"x".repeat(20_000), 100);
        assert!(capped.chars().count() < 500);
    }

    #[test]
    fn disclosure_caps_and_hooks() {
        assert!(skill_resident_line("s", &"d".repeat(500)).chars().count() <= 185);
        assert_eq!(cap_memory_index("a\nb\nc", 2, 100), "a\nb");
        assert_eq!(pre_tool_hook("shell_exec", "rm -rf /tmp/x", 0, 0), HookOutcome::RequireApproval("destructive command"));
        assert_eq!(pre_tool_hook("workspace_read", "a.txt", 100, 100), HookOutcome::Block("token budget exceeded"));
        assert_eq!(pre_tool_hook("http_fetch", "https://example.com", 0, 0), HookOutcome::RequireApproval("external transmission"));
        assert_eq!(pre_tool_hook("workspace_read", "a.txt", 0, 0), HookOutcome::Proceed);
        // Full autonomy: deletion/external/payment run without asking;
        // the owner's token budget still blocks.
        assert_eq!(evaluate(PermissionMode::Full, &[], "shell_exec", "rm -rf x", Risk::Payment, false, false), Decision::Allow);
        assert_eq!(pre_tool_hook_for(PermissionMode::Full, "shell_exec", "rm -rf x", 0, 0), HookOutcome::Proceed);
        assert_eq!(pre_tool_hook_for(PermissionMode::Full, "http_fetch", "https://x", 0, 0), HookOutcome::Proceed);
        assert_eq!(pre_tool_hook_for(PermissionMode::Full, "shell_exec", "rm -rf x", 100, 100), HookOutcome::Block("token budget exceeded"));
        assert_eq!(PermissionMode::parse("full"), Some(PermissionMode::Full));
    }
}
