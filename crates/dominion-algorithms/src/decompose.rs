//! Evidence-linked task decomposition over the turn's frozen acceptance contract.
//! This planner never invents checks from wording or model-authored steps.
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

pub const KERNELS: &[&str] = &["acceptance-lineage-dag-2026"];

fn kernel(algorithm: &Value) -> &str {
    algorithm["implementation"].as_str()
        .or_else(|| algorithm["variant"].as_str())
        .filter(|candidate| KERNELS.contains(candidate))
        .unwrap_or("acceptance-lineage-dag-2026")
}

pub fn decompose(input: &str, algorithm: &Value) -> Value {
    decompose_with_acceptance(input, algorithm, &Value::Null)
}

/// Creates an ordered obligation DAG only from frozen, engine-owned checks.
/// Unknown, duplicate, inferred, or truncated predicates remain visible as
/// unresolved data and never authorize a success claim.
pub fn decompose_with_acceptance(input: &str, algorithm: &Value, checks: &Value) -> Value {
    let selected = kernel(algorithm);
    let all = checks.as_array().map(Vec::as_slice).unwrap_or(&[]);
    let mut seen = HashSet::new();
    let mut by_ordinal: HashMap<usize, String> = HashMap::new();
    let mut subtasks = Vec::new();
    let mut edges = Vec::new();
    let mut duplicate = 0usize;
    let mut unsupported = 0usize;
    let mut invalid_dependencies = 0usize;
    let mut inferred = 0usize;

    for (index, check) in all.iter().take(20).enumerate() {
        let canonical = check.to_string();
        if !seen.insert(canonical.clone()) { duplicate += 1; continue; }
        let kind = check["type"].as_str().unwrap_or("");
        let recognized = matches!(kind,
            "file_exists" | "file_absent" | "file_changed" |
            "file_contains" | "file_equals" | "file_replace_exact" |
            "tool_succeeded" | "command_succeeded");
        if !recognized { unsupported += 1; }
        if check["inferred"] == true { inferred += 1; }
        let check_id = format!("obligation-{}", dominion_contracts::identity::stable_id(&[input, &canonical]));
        let subject = check["path"].as_str().or_else(|| check["tool"].as_str())
            .or_else(|| check["command"].as_str()).unwrap_or("unresolved");
        let display = subject.chars().take(160).collect::<String>();
        let mut depends_on = Vec::new();
        if let Some(earlier) = check["dependsOnCheck"].as_u64() {
            let ordinal = earlier as usize;
            if ordinal == 0 || ordinal > index { invalid_dependencies += 1; }
            else if let Some(parent) = by_ordinal.get(&ordinal) {
                depends_on.push(parent.clone());
                edges.push(json!({"from":parent,"to":check_id,"basis":"frozen_criterion"}));
            } else { invalid_dependencies += 1; }
        }
        by_ordinal.insert(index + 1, check_id.clone());
        subtasks.push(json!({
            "index":subtasks.len()+1,"id":check_id,
            "text":format!("검증 {kind}: {display}"),"obligation":check,
            "dependsOn":depends_on,
            "status":if recognized {"pending_evidence"} else {"unsupported_verifier"},
            "origin":if check["inferred"]==true {"inferred_acceptance"} else {"frozen_acceptance"},
            "proof":"not_yet_observed"
        }));
    }
    if subtasks.is_empty() && !input.trim().is_empty() {
        subtasks.push(json!({"index":1,"text":input.trim(),"status":"unverified_owner_request",
            "origin":"owner_message","proof":"no_frozen_acceptance"}));
    }
    let blocked = unsupported > 0 || invalid_dependencies > 0 || all.len() > 20;
    let recorded = subtasks.iter().filter(|step|step["obligation"].is_object()).count();
    json!({
        "kernel":selected,"subtasks":subtasks,"edges":edges,"qualityScore":Value::Null,
        "quality":{"measurement":"frozen_obligation_lineage_not_model_score",
            "criteriaReceived":all.len(),"criteriaRecorded":recorded,"duplicateCriteria":duplicate,
            "unsupportedCriteria":unsupported,"invalidDependencies":invalid_dependencies,
            "inferredCriteria":inferred,"truncatedCriteria":all.len().saturating_sub(20),
            "executableClaimsAuthorized":false,"allVerifiable":!blocked && !all.is_empty()},
        "revision":algorithm["revision"]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn algorithm(implementation:&str)->Value { json!({"kind":"task.decomposition","implementation":implementation}) }
    #[test]
    fn frozen_checks_become_exact_ordered_obligations_with_provenance() {
        let checks=json!([
            {"type":"file_exists","path":"out/a.txt"},
            {"type":"file_contains","path":"out/a.txt","needle":"READY","dependsOnCheck":1}
        ]);
        let plan=decompose_with_acceptance("create and verify",&algorithm("acceptance-lineage-dag-2026"),&checks);
        assert_eq!(plan["kernel"],"acceptance-lineage-dag-2026");
        assert_eq!(plan["subtasks"].as_array().unwrap().len(),2);
        assert_eq!(plan["subtasks"][1]["obligation"]["needle"],"READY");
        assert_eq!(plan["edges"].as_array().unwrap().len(),1);
        assert_eq!(plan["quality"]["allVerifiable"],true);
        assert_eq!(plan["quality"]["executableClaimsAuthorized"],false);
    }
    #[test]
    fn duplicates_unknown_predicates_and_invalid_edges_stay_unverified() {
        let check=json!({"type":"model_says_ok","dependsOnCheck":8});
        let checks=json!([check.clone(),check]);
        let plan=decompose_with_acceptance("write",&algorithm("acceptance-lineage-dag-2026"),&checks);
        assert_eq!(plan["quality"]["duplicateCriteria"],1);
        assert_eq!(plan["quality"]["unsupportedCriteria"],1);
        assert_eq!(plan["quality"]["invalidDependencies"],1);
        assert_eq!(plan["quality"]["allVerifiable"],false);
        assert_eq!(plan["subtasks"][0]["proof"],"not_yet_observed");
    }
    #[test]
    fn old_kernel_ids_cannot_select_a_legacy_planner() {
        let plan=decompose("read settings, run tests",&algorithm("clause-split"));
        assert_eq!(plan["kernel"],"acceptance-lineage-dag-2026");
        assert_eq!(plan["subtasks"].as_array().unwrap().len(),1);
        assert_eq!(plan["subtasks"][0]["status"],"unverified_owner_request");
    }
    #[test]
    fn empty_owner_request_has_no_fabricated_obligation() {
        let plan=decompose(" ",&algorithm("acceptance-lineage-dag-2026"));
        assert!(plan["subtasks"].as_array().unwrap().is_empty());
    }
}
