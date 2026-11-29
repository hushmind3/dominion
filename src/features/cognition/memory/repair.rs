//! repair — memory boundary with independently replaceable behavior.
use super::*;

/// Repair summaries created before scope-preserving compression existed.
/// When the archived originals disagree about visibility, restore originals
/// and retire the unsafe mixed summary instead of guessing a shared scope.
pub fn repair_legacy_compressions(store: &Store) -> usize {
    let mut repairs = 0usize;
    for mut summary in store.all("memory") {
        if summary["source"].as_str() != Some("compression")
            || summary["status"].as_str() != Some("active")
            || summary["scopeRepairVersion"].as_u64() == Some(1)
        { continue; }
        let Some(summary_id) = summary["id"].as_str().map(str::to_string) else {
            continue;
        };
        let Some(ids) = summary["compressedFrom"].as_array() else { continue };
        if ids.is_empty() { continue; }
        let originals = ids.iter()
            .filter_map(|id| id.as_str().and_then(|id| store.get("memory", id)))
            .collect::<Vec<_>>();
        let fields = ["scope", "partitionKey", "agentId", "sessionId",
            "sourceAuthorKey", "type"];
        let same_scope = originals.len() == ids.len()
            && originals.iter().all(|record| {
                record["compressedInto"].as_str() == Some(summary_id.as_str())
                    && record["status"].as_str() == Some("archived")
            })
            && originals.first().is_some_and(|first| originals.iter().all(|record| {
                fields.iter().all(|field| record[*field] == first[*field])
            }));
        if same_scope {
            let first = &originals[0];
            for field in fields {
                summary[field] = first[field].clone();
            }
            summary["scopeRepairVersion"] = json!(1);
            if store.put("memory", &summary).is_some() {
                repairs += 1;
            }
        } else {
            // A single summary cannot safely represent different disclosure
            // scopes. Preserve the archived evidence and reactivate only
            // originals actually linked to this summary.
            for record in &originals {
                let Some(id) = record["id"].as_str() else { continue };
                if record["status"].as_str() == Some("archived")
                    && record["compressedInto"].as_str() == Some(summary_id.as_str())
                {
                    store.patch_if("memory", id, "status", &json!("archived"), &json!({
                        "status": "active",
                        "lastUsedAt": chrono::Utc::now().to_rfc3339(),
                        "restoredFromUnsafeCompression": summary_id,
                    }));
                }
            }
            summary["status"] = json!("archived");
            summary["scopeRepairVersion"] = json!(1);
            summary["archiveReason"] = json!("unsafe mixed-scope legacy compression");
            if store.put("memory", &summary).is_some() {
                repairs += 1;
            }
        }
    }
    repairs
}

/// Runs evidence-driven model-free maintenance independently for each bot.
/// Only a new eligible evidence snapshot is scored. Repeated idle sweeps
/// cannot inflate the UCB success/failure counters.
pub async fn learning_sweep(state: &crate::state::AppState) -> usize {
    // Run once per legacy summary before any new forgetting/compression.
    repair_legacy_compressions(&state.store);
    let owners = state.store.all("memory").into_iter()
        .filter(|record| record["status"].as_str() == Some("active"))
        .map(|record| maintenance_owner(&record).to_string())
        .collect::<BTreeSet<_>>();
    let mut evaluated = 0usize;
    for owner in owners {
        for kind in ["memory.forgetting", "memory.compaction", "memory.compression"] {
            let Some(preview) = crate::engine::algorithms::choose_for_agent(
                state, kind, Some(&owner), None,
            ) else { continue };
            let (preview_changed, eligible) = if kind == "memory.forgetting" {
                forget_sweep_kernel(&state.store, &preview, Some(&owner), true)
            } else if kind == "memory.compaction" {
                compact_sweep_kernel(&state.store, &preview, Some(&owner), true)
            } else {
                compression_sweep_kernel(&state.store, &preview, Some(&owner), true).await
            };
            let _ = preview_changed;
            if eligible.is_empty() { continue; }
            let revision = preview["revision"].as_str().unwrap_or("");
            let fingerprint = stable_id(&[
                &owner, kind, revision, &eligible.join(","),
            ]);
            let observation_id = format!("memory-maintenance-{fingerprint}");
            if state.store.get("memory_maintenance_observation", &observation_id).is_some() {
                continue;
            }
            // Preservation is a legitimate policy, not a failed deletion.
            // Abstention is recorded but does not influence success/failure UCB
            // until downstream evidence can establish whether keeping helped.
            let kernel = preview["implementation"].as_str()
                .or_else(|| preview["variant"].as_str()).unwrap_or("");
            if matches!(kernel, "never" | "none") {
                state.store.put("memory_maintenance_observation", &json!({
                    "id": observation_id, "agentId": owner, "kind": kind,
                    "revision": preview["revision"], "eligibleIds": eligible,
                    "changed": 0, "status": "abstained",
                    "metric": "preservation_no_quality_label",
                    "observedAt": chrono::Utc::now().to_rfc3339(), "modelCalls": 0
                }));
                evaluated += 1;
                continue;
            }
            let execution_id = format!("memory-maintenance-run-{}", uuid::Uuid::new_v4());
            let selected = crate::engine::algorithms::choose_for_agent(
                state, kind, Some(&owner), Some(&execution_id),
            ).unwrap_or(preview);
            let (changed, observed) = if kind == "memory.forgetting" {
                forget_sweep_kernel(&state.store, &selected, Some(&owner), false)
            } else if kind == "memory.compaction" {
                compact_sweep_kernel(&state.store, &selected, Some(&owner), false)
            } else {
                compression_sweep_kernel(&state.store, &selected, Some(&owner), false).await
            };
            // Domain signal: a kernel either acted on every independently
            // eligible stale/duplicate record or it did not. No task-success
            // fallback is involved. This measures maintenance coverage, not
            // downstream response quality.
            let success = !observed.is_empty() && changed == observed.len();
            crate::engine::algorithms::mark_signal(
                state, &execution_id, kind, success,
            );
            crate::engine::algorithms::finalize_execution(
                state, &json!({"id":execution_id,"taskOutcome":"failed"}),
            );
            state.store.put("memory_maintenance_observation", &json!({
                "id":observation_id, "agentId":owner, "kind":kind,
                "executionId":execution_id,"revision":selected["revision"],
                "eligibleIds":observed, "changed":changed,"success":success,
                "metric":"maintenance_coverage_proxy",
                "observedAt":chrono::Utc::now().to_rfc3339(),
                "modelCalls":0
            }));
            evaluated += 1;
        }
    }
    evaluated
}
