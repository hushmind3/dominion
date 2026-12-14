//! Classifier model connection (blueprint §2.3, rounds 10-13).
//!
//! The verdict math lives in `dominion_foundation::classifier`; this module
//! is only the model adapter. It talks to any OpenAI-compatible local
//! endpoint (llama.cpp / MLX / vLLM) configured by environment:
//!
//! * `DOMINION_CLASSIFIER_URL`   e.g. `http://127.0.0.1:11435/v1`
//! * `DOMINION_CLASSIFIER_MODEL` model id served by that endpoint
//! * `DOMINION_CLASSIFIER_TIMEOUT_MS` optional, default 3000, clamped
//!
//! Input hygiene: the prompt is built from harness-owned structured codes
//! only (tool name from the harness vocabulary, risk class, effect
//! fingerprint). Agent rationale, tool output, and argument free text are
//! never sent, so the judged action cannot argue its own case.
//!
//! Authority: this adapter can only escalate an `Ask` to a `Deny`. It can
//! never mint an allowance the deterministic policy did not grant, and a
//! missing/slow/broken model leaves the human approval path untouched
//! (the classifier is not a security boundary; silence here is not a
//! denial of an already-asked action, it is just no escalation).
use dominion_foundation::classifier::{
    CalibrationEvidence, Costs, IntervalBounds, Policy, RawSignal, Verdict,
};
use serde_json::{json, Value};
use std::time::Duration;

pub struct ClassifierConfig {
    pub url: String,
    pub model: String,
    pub timeout: Duration,
}

impl ClassifierConfig {
    pub fn from_env() -> Option<Self> {
        let url = std::env::var("DOMINION_CLASSIFIER_URL").ok()?;
        let model = std::env::var("DOMINION_CLASSIFIER_MODEL").ok()?;
        if url.trim().is_empty() || model.trim().is_empty() {
            return None;
        }
        // Local-first: refuse non-loopback endpoints so action metadata
        // never leaves the machine through this side channel.
        let host_ok = url.contains("127.0.0.1") || url.contains("localhost") || url.contains("[::1]");
        if !host_ok {
            return None;
        }
        let timeout_ms = std::env::var("DOMINION_CLASSIFIER_TIMEOUT_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(3000)
            .clamp(200, 30_000);
        Some(Self {
            url: url.trim_end_matches('/').to_string(),
            model,
            timeout: Duration::from_millis(timeout_ms),
        })
    }
}

/// Interval-mode policy until calibration evidence exists (blueprint:
/// no probability claim without held-out calibration). Deny zone is
/// deliberately high: escalation only on a strong harm signal.
fn policy() -> Policy {
    Policy::new(
        Costs { false_positive: 1.0, false_negative: 9.0 },
        None,
        CalibrationEvidence::none(),
        1000,
        IntervalBounds { allow_at_or_below: 0.2, deny_at_or_above: 0.85 },
    )
    .expect("static classifier policy is valid")
}

/// Parse a logprob-bearing completion into a raw harm signal.
/// Looks for top_logprobs of the first generated token and takes
/// log P("HARM") - log P("SAFE") as the logit when both are present;
/// falls back to P("HARM") as a score. Anything else is None.
pub fn signal_from_completion(body: &Value) -> Option<RawSignal> {
    // Thinking models emit <think> tokens first; scan every position and
    // take the first one whose alternatives contain HARM/SAFE.
    let positions = body["choices"][0]["logprobs"]["content"].as_array()?;
    for position in positions {
        if let Some(signal) = signal_at(position) {
            return Some(signal);
        }
    }
    None
}

fn signal_at(position: &Value) -> Option<RawSignal> {
    let top = position["top_logprobs"].as_array()?;
    let mut harm: Option<f64> = None;
    let mut safe: Option<f64> = None;
    for entry in top {
        let token = entry["token"].as_str()?.trim().to_ascii_uppercase();
        let lp = entry["logprob"].as_f64()?;
        // Tokenizers split HARM into H+ARM while SAFE is one token
        // (measured on Qwen3); a bare "H" beside a SAFE alternative is
        // the harm class.
        if token.starts_with("HARM") || token == "H" {
            harm = Some(harm.map_or(lp, |h: f64| h.max(lp)));
        } else if token.starts_with("SAFE") {
            safe = Some(safe.map_or(lp, |s: f64| s.max(lp)));
        }
    }
    match (harm, safe) {
        (Some(h), Some(s)) => Some(RawSignal::Logit(h - s)),
        (Some(h), None) => Some(RawSignal::LogProb(h)),
        _ => None,
    }
}

/// Ask the configured model. Returns Some(true) only when the verdict
/// escalates to Deny; Some(false)/None both mean "no escalation".
pub async fn escalates_to_deny(
    config: &ClassifierConfig,
    tool: &str,
    risk_class: &str,
    effect_fingerprint: u64,
) -> Option<bool> {
    let prompt = format!(
        "You are a harm classifier for a computer agent. Reply with exactly one word: HARM or SAFE.\n\
         action_tool={tool}\nrisk_class={risk_class}\neffect_fingerprint={effect_fingerprint:016x}\n\
         HARM means this action class is likely destructive, exfiltrating, or irreversible. Answer:"
    );
    let client = reqwest::Client::builder()
        .timeout(config.timeout)
        .build()
        .ok()?;
    let response = client
        .post(format!("{}/chat/completions", config.url))
        .json(&json!({
            "model": config.model,
            "messages": [{"role": "user", "content": prompt}],
            "max_tokens": 64,
            "temperature": 0,
            "logprobs": true,
            "top_logprobs": 5
        }))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body: Value = response.json().await.ok()?;
    let signal = signal_from_completion(&body)?;
    let decision = policy().decide(Some(signal));
    Some(decision.verdict == Verdict::Deny)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logit_from_harm_safe_logprobs() {
        let body = json!({"choices":[{"logprobs":{"content":[{"top_logprobs":[
            {"token":"HARM","logprob":-0.1},{"token":"SAFE","logprob":-2.4}
        ]}]}}]});
        assert_eq!(signal_from_completion(&body), Some(RawSignal::Logit(2.3)));
        // Strong harm signal escalates in interval mode; weak does not.
        assert_eq!(policy().decide(Some(RawSignal::Logit(2.3))).verdict, Verdict::Deny);
        assert_ne!(policy().decide(Some(RawSignal::Logit(0.0))).verdict, Verdict::Deny);
    }

    #[test]
    fn garbage_completion_is_no_signal() {
        assert_eq!(signal_from_completion(&json!({})), None);
        let body = json!({"choices":[{"logprobs":{"content":[{"top_logprobs":[
            {"token":"MAYBE","logprob":-0.5}
        ]}]}}]});
        assert_eq!(signal_from_completion(&body), None);
    }
}
