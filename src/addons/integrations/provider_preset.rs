//! Provider preset contract: (role tier × data class × quota) plus a
//! capability-exam floor (blueprint §16, research rounds 14 and 21).
//!
//! A tier is an operator declaration on the provider/model/endpoint record,
//! never inferred from the model name or parameter count: a new 4B can beat
//! an old 8B at tool selection while abstaining far worse. A tiered route
//! only opens when a fresh capability exam (tool selection, abstention,
//! schema validity, long-context recall) clears the tier floor by Wilson
//! lower bound, and fallback from a tiered route only reaches candidates in
//! the same tier, with a data class at least as strict, compatible quota,
//! and their own passing exam. Unknown values fail closed for tiered
//! routes; untiered legacy records keep their previous behaviour except
//! that any axis they do declare is honoured during fallback too.
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Scout,
    Worker,
    Lead,
    Reviewer,
}

impl Tier {
    fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "scout" => Some(Self::Scout),
            "worker" => Some(Self::Worker),
            "lead" | "orchestrator" => Some(Self::Lead),
            "reviewer" => Some(Self::Reviewer),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Scout => "scout",
            Self::Worker => "worker",
            Self::Lead => "lead",
            Self::Reviewer => "reviewer",
        }
    }
    /// (tool selection, abstention, schema validity, long-context recall)
    /// Wilson 95% lower-bound floors for the capability exam.
    fn exam_floors(self) -> [f64; 4] {
        match self {
            Self::Scout => [0.70, 0.70, 0.90, 0.70],
            Self::Worker => [0.80, 0.80, 0.95, 0.80],
            Self::Lead | Self::Reviewer => [0.90, 0.90, 0.98, 0.90],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DataClass {
    /// Retention/training policy unknown or permissive. The default for a
    /// remote endpoint that declares nothing.
    Any = 0,
    NoTrain = 1,
    Zdr = 2,
    LocalOnly = 3,
}

impl DataClass {
    fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "any" => Some(Self::Any),
            "no-train" | "no_train" | "notrain" => Some(Self::NoTrain),
            "zdr" | "zero-retention" | "zero_retention" => Some(Self::Zdr),
            "local-only" | "local_only" | "local" => Some(Self::LocalOnly),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Quota {
    pub requests_per_minute: Option<u64>,
    pub daily_budget_usd: Option<f64>,
    pub max_concurrency: Option<u64>,
}

impl Quota {
    fn declared(&self) -> bool {
        self.requests_per_minute.is_some()
            || self.daily_budget_usd.is_some()
            || self.max_concurrency.is_some()
    }
    /// Capacity axes (RPM, concurrency) must not shrink on fallback; the
    /// daily budget is a spend ceiling, so it must not grow. An axis the
    /// primary declares but the candidate leaves unknown is not compatible.
    fn fallback_compatible(&self, candidate: &Quota) -> bool {
        let capacity_ok = |primary: Option<u64>, other: Option<u64>| match primary {
            None => true,
            Some(limit) => other.is_some_and(|value| value >= limit),
        };
        capacity_ok(self.requests_per_minute, candidate.requests_per_minute)
            && capacity_ok(self.max_concurrency, candidate.max_concurrency)
            && match self.daily_budget_usd {
                None => true,
                Some(limit) => candidate
                    .daily_budget_usd
                    .is_some_and(|value| value <= limit),
            }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    pub tier: Option<Tier>,
    /// A tier/data-class field was present but unparsable. Fail closed
    /// instead of silently treating the route as untiered.
    pub invalid_declaration: bool,
    pub data_class: DataClass,
    pub data_class_declared: bool,
    pub quota: Quota,
    pub exam_passed: bool,
}

/// Exam records expire: a model alias can silently point at a new build,
/// and yesterday's pass says nothing about today's weights.
const EXAM_MAX_AGE_DAYS: i64 = 90;

fn layers<'a>(provider: &'a Value, model: &str) -> Vec<&'a Value> {
    let endpoint = provider["endpointId"]
        .as_str()
        .filter(|id| !id.is_empty())
        .or_else(|| provider["baseUrl"].as_str())
        .unwrap_or("");
    vec![
        &provider["endpointModelCapabilities"][endpoint][model],
        &provider["endpointCapabilities"][endpoint],
        &provider["modelCapabilities"][model],
        &provider["capabilities"],
        provider,
    ]
}

fn read_string(provider: &Value, model: &str, keys: &[&str]) -> Option<String> {
    for layer in layers(provider, model) {
        for key in keys {
            if let Some(value) = layer[*key].as_str().filter(|v| !v.trim().is_empty()) {
                return Some(value.to_string());
            }
            if let Some(value) = layer["preset"][*key]
                .as_str()
                .filter(|v| !v.trim().is_empty())
            {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn read_u64(provider: &Value, model: &str, keys: &[&str]) -> Option<u64> {
    for layer in layers(provider, model) {
        for key in keys {
            if let Some(value) = layer[*key].as_u64().filter(|v| *v > 0) {
                return Some(value);
            }
            if let Some(value) = layer["preset"][*key].as_u64().filter(|v| *v > 0) {
                return Some(value);
            }
            if let Some(value) = layer["quota"][*key].as_u64().filter(|v| *v > 0) {
                return Some(value);
            }
        }
    }
    None
}

fn read_f64(provider: &Value, model: &str, keys: &[&str]) -> Option<f64> {
    for layer in layers(provider, model) {
        for key in keys {
            for source in [layer, &layer["preset"], &layer["quota"]] {
                if let Some(value) = source[*key].as_f64().filter(|v| *v > 0.0) {
                    return Some(value);
                }
            }
        }
    }
    None
}

/// Wilson score lower bound (95%). A perfect 40/40 only proves ~91%, so a
/// small exam cannot promote a route past a high floor by luck.
fn wilson_lower(passed: u64, total: u64) -> f64 {
    if total == 0 || passed > total {
        return 0.0;
    }
    let n = total as f64;
    let p = passed as f64 / n;
    let z = 1.96_f64;
    let denominator = 1.0 + z * z / n;
    let centre = p + z * z / (2.0 * n);
    let margin = z * ((p * (1.0 - p) + z * z / (4.0 * n)) / n).sqrt();
    ((centre - margin) / denominator).clamp(0.0, 1.0)
}

fn exam_metric(exam: &Value, names: &[&str]) -> Option<(u64, u64)> {
    for name in names {
        let metric = &exam[*name];
        let passed = metric["passed"]
            .as_u64()
            .or_else(|| exam[format!("{name}Passed")].as_u64());
        let total = metric["total"]
            .as_u64()
            .or_else(|| exam[format!("{name}Total")].as_u64());
        if let (Some(passed), Some(total)) = (passed, total) {
            return Some((passed, total));
        }
    }
    None
}

fn exam_passed(provider: &Value, model: &str, tier: Tier, now: chrono::DateTime<chrono::Utc>) -> bool {
    let exam = &provider["observedModelCapabilities"][model]["capabilityExam"];
    let fresh = exam["examinedAt"]
        .as_str()
        .and_then(|stamp| chrono::DateTime::parse_from_rfc3339(stamp).ok())
        .is_some_and(|at| {
            let age = now.signed_duration_since(at.with_timezone(&chrono::Utc));
            age.num_days() >= 0 && age.num_days() <= EXAM_MAX_AGE_DAYS
        });
    if !fresh {
        return false;
    }
    let metrics = [
        exam_metric(exam, &["toolSelection", "tool_selection"]),
        exam_metric(exam, &["abstention", "noToolAbstention"]),
        exam_metric(exam, &["schemaValidity", "schema_validity"]),
        exam_metric(exam, &["longContextRecall", "long_context_recall"]),
    ];
    metrics
        .iter()
        .zip(tier.exam_floors())
        .all(|(metric, floor)| {
            metric.is_some_and(|(passed, total)| wilson_lower(passed, total) >= floor)
        })
}

pub fn preset_for(provider: &Value, model: &str, now: chrono::DateTime<chrono::Utc>) -> Preset {
    let tier_text = read_string(provider, model, &["presetTier", "roleTier"]);
    let tier = tier_text.as_deref().and_then(Tier::parse);
    let data_text = read_string(provider, model, &["dataClass", "data_class"]);
    let data_class = data_text.as_deref().and_then(DataClass::parse);
    let invalid_declaration = (tier_text.is_some() && tier.is_none())
        || (data_text.is_some() && data_class.is_none());
    Preset {
        tier,
        invalid_declaration,
        data_class: data_class.unwrap_or(DataClass::Any),
        data_class_declared: data_class.is_some(),
        quota: Quota {
            requests_per_minute: read_u64(provider, model, &["requestsPerMinute"]),
            daily_budget_usd: read_f64(provider, model, &["dailyBudgetUsd", "quotaDailyUsd"]),
            max_concurrency: read_u64(provider, model, &["maxConcurrency"]),
        },
        exam_passed: tier.is_some_and(|tier| exam_passed(provider, model, tier, now)),
    }
}

/// A tiered route opens only with a passing exam. Untiered legacy records
/// are not retroactively gated.
pub fn require_preset_floor(preset: &Preset) -> Result<(), String> {
    if preset.invalid_declaration {
        return Err("공급자 프리셋 선언(등급·데이터등급)을 해석할 수 없습니다.".into());
    }
    if let Some(tier) = preset.tier {
        if !preset.exam_passed {
            return Err(format!(
                "{} 등급 경로는 유효한 능력 시험 기록이 필요합니다(도구선택·기권·스키마·장문맥 회상, {}일 이내).",
                tier.label(),
                EXAM_MAX_AGE_DAYS
            ));
        }
    }
    Ok(())
}

/// Whether `candidate` may take over a turn that started on `primary`.
/// Tiered primaries only fall back within the same tier; declared data
/// class and quota axes bind even for untiered primaries.
pub fn fallback_eligible(primary: &Preset, candidate: &Preset) -> bool {
    if primary.invalid_declaration || candidate.invalid_declaration {
        return false;
    }
    if let Some(tier) = primary.tier {
        if candidate.tier != Some(tier) || !candidate.exam_passed {
            return false;
        }
    }
    if primary.data_class_declared && candidate.data_class < primary.data_class {
        return false;
    }
    if primary.quota.declared() && !primary.quota.fallback_compatible(&candidate.quota) {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn now() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-12-14T00:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc)
    }

    fn exam(passed: u64, total: u64, examined_at: &str) -> Value {
        json!({
            "examinedAt": examined_at,
            "toolSelection": {"passed": passed, "total": total},
            "abstention": {"passed": passed, "total": total},
            "schemaValidity": {"passed": total, "total": total},
            "longContextRecall": {"passed": passed, "total": total}
        })
    }

    fn lead_provider(id: &str, exam_value: Value) -> Value {
        json!({
            "id": id, "baseUrl": "https://example.test/v1", "model": "m",
            "presetTier": "lead", "dataClass": "zdr",
            "requestsPerMinute": 10, "dailyBudgetUsd": 5.0, "maxConcurrency": 2,
            "observedModelCapabilities": {"m": {"capabilityExam": exam_value}}
        })
    }

    #[test]
    fn wilson_lower_bound_keeps_small_exams_honest() {
        assert!(wilson_lower(40, 40) < 0.92);
        assert!(wilson_lower(400, 400) > 0.98);
        assert_eq!(wilson_lower(0, 0), 0.0);
        assert_eq!(wilson_lower(5, 4), 0.0);
    }

    #[test]
    fn tiered_route_requires_fresh_passing_exam() {
        // 380/400 on every axis clears the lead floors by lower bound.
        let passing = lead_provider("a", exam(380, 400, "2026-12-01T00:00:00Z"));
        let preset = preset_for(&passing, "m", now());
        assert_eq!(preset.tier, Some(Tier::Lead));
        assert!(preset.exam_passed);
        assert!(require_preset_floor(&preset).is_ok());

        // A perfect but tiny exam cannot prove the lead floor.
        let tiny = lead_provider("b", exam(40, 40, "2026-12-01T00:00:00Z"));
        assert!(require_preset_floor(&preset_for(&tiny, "m", now())).is_err());

        // Expired or missing exams fail closed; untiered records do not.
        let stale = lead_provider("c", exam(380, 400, "2026-01-01T00:00:00Z"));
        assert!(require_preset_floor(&preset_for(&stale, "m", now())).is_err());
        let missing = json!({"id":"d","baseUrl":"https://x/v1","model":"m","presetTier":"lead"});
        assert!(require_preset_floor(&preset_for(&missing, "m", now())).is_err());
        let legacy = json!({"id":"e","baseUrl":"https://x/v1","model":"m"});
        assert!(require_preset_floor(&preset_for(&legacy, "m", now())).is_ok());

        // An unparsable declaration is not silently untiered.
        let invalid = json!({"id":"f","baseUrl":"https://x/v1","model":"m","presetTier":"boss"});
        assert!(require_preset_floor(&preset_for(&invalid, "m", now())).is_err());
    }

    #[test]
    fn fallback_stays_in_tier_data_class_and_quota() {
        let primary = preset_for(
            &lead_provider("primary", exam(380, 400, "2026-12-01T00:00:00Z")),
            "m",
            now(),
        );
        let twin = preset_for(
            &lead_provider("twin", exam(390, 400, "2026-12-01T00:00:00Z")),
            "m",
            now(),
        );
        assert!(fallback_eligible(&primary, &twin));

        let mut worker = lead_provider("worker", exam(390, 400, "2026-12-01T00:00:00Z"));
        worker["presetTier"] = json!("worker");
        assert!(!fallback_eligible(&primary, &preset_for(&worker, "m", now())));

        let mut weaker_data = lead_provider("any", exam(390, 400, "2026-12-01T00:00:00Z"));
        weaker_data["dataClass"] = json!("any");
        assert!(!fallback_eligible(
            &primary,
            &preset_for(&weaker_data, "m", now())
        ));

        let mut tighter_rpm = lead_provider("slow", exam(390, 400, "2026-12-01T00:00:00Z"));
        tighter_rpm["requestsPerMinute"] = json!(2);
        assert!(!fallback_eligible(
            &primary,
            &preset_for(&tighter_rpm, "m", now())
        ));

        let mut bigger_budget = lead_provider("pricey", exam(390, 400, "2026-12-01T00:00:00Z"));
        bigger_budget["dailyBudgetUsd"] = json!(50.0);
        assert!(!fallback_eligible(
            &primary,
            &preset_for(&bigger_budget, "m", now())
        ));

        let mut unknown_quota = lead_provider("unknown", exam(390, 400, "2026-12-01T00:00:00Z"));
        unknown_quota
            .as_object_mut()
            .unwrap()
            .remove("requestsPerMinute");
        assert!(!fallback_eligible(
            &primary,
            &preset_for(&unknown_quota, "m", now())
        ));

        // Declared axes bind untiered primaries too; undeclared ones do not.
        let untiered = preset_for(
            &json!({"id":"u","baseUrl":"https://x/v1","model":"m","dataClass":"zdr"}),
            "m",
            now(),
        );
        assert!(!fallback_eligible(&untiered, &preset_for(&weaker_data, "m", now())));
        let legacy = preset_for(&json!({"id":"l","baseUrl":"https://x/v1","model":"m"}), "m", now());
        assert!(fallback_eligible(&legacy, &preset_for(&weaker_data, "m", now())));
    }

    #[test]
    fn model_scoped_declaration_wins_over_provider_default() {
        let provider = json!({
            "id":"p","baseUrl":"https://x/v1","model":"small",
            "presetTier":"scout","dataClass":"any",
            "modelCapabilities":{"big":{"presetTier":"lead","dataClass":"zdr"}},
            "observedModelCapabilities":{"big":{"capabilityExam":
                exam(380,400,"2026-12-01T00:00:00Z")}}
        });
        assert_eq!(preset_for(&provider, "small", now()).tier, Some(Tier::Scout));
        let big = preset_for(&provider, "big", now());
        assert_eq!(big.tier, Some(Tier::Lead));
        assert_eq!(big.data_class, DataClass::Zdr);
        assert!(big.exam_passed);
    }
}
