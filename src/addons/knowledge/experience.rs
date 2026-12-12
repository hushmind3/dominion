//! Experience bank: concrete task cases with outcomes, lessons and usage.
//! Unlike free-form memories, these are retrieved by task similarity and fed
//! into planning so failures are avoided and successful procedures reused.
use crate::engine::memory::{self, MemoryScope};
use crate::state::AppState;
use serde_json::{json, Value};
use std::{collections::{HashMap,BTreeMap}, sync::{Mutex,OnceLock}};

use dominion_algorithms::memory::normalize;
use dominion_algorithms::experience::{tokens,signature,input_shape,observed_success,observed_failure,rank_authorized};
pub(crate) use dominion_algorithms::experience::failure_class;

fn adaptive_cache() -> &'static Mutex<HashMap<String,Vec<String>>> {
 static CACHE:OnceLock<Mutex<HashMap<String,Vec<String>>>>=OnceLock::new();
 CACHE.get_or_init(||Mutex::new(HashMap::new()))
}
fn adaptive_key(state:&AppState,scope:&MemoryScope,query:&str,execution_id:Option<&str>)->String{
 let version=match state.store.experience_corpus_revision(){
     Ok((epoch,revision))=>format!("{epoch}:{revision}"),
     Err(_)=>{
         // Older restored snapshots might lack the revision table. Scan
         // content only in that fallback, instead of risking a stale key.
         let corpus=state.store.all(crate::kinds::memory::EXPERIENCE).iter().map(|record|format!(
             "{}:{}:{}:{}:{}",
             record["id"].as_str().unwrap_or(""),
             record["status"].as_str().unwrap_or(""),
             record["request"].as_str().unwrap_or(""),
             record["lesson"].as_str().unwrap_or(""),
             record["signature"].as_str().unwrap_or("")))
             .collect::<Vec<_>>().join("\n");
         memory::stable_id(&[&corpus])
     }
 };
 let embedding_model=std::env::var("DOMINION_EMBEDDING_MODEL").unwrap_or_default();
 let rerank_url=std::env::var("DOMINION_RERANK_URL").unwrap_or_default();
 memory::stable_id(&[
     &state.config.data_dir.to_string_lossy(),&scope.partition_key,
     scope.agent_id.as_deref().unwrap_or(""),query,execution_id.unwrap_or(""),
     &version,&embedding_model,&rerank_url,
 ])
}
/// Union bounded recent cases with lexically precise older experiences
/// before optional embeddings. Never spend more than 256 local vector inputs.
fn hybrid_prime_pool(query:&str,candidates:Vec<Value>,failure_weight:f64)->Vec<Value>{
 const CAP:usize=256;
 const RECENT:usize=224;
 const LEXICAL:usize=32;
 if candidates.len()<=CAP{return candidates;}
 let ranked=dominion_algorithms::experience::ranked_indices(
     query,&candidates,failure_weight,LEXICAL);
 let mut included=vec![false;candidates.len()];
 let mut selected=RECENT;
 for slot in included.iter_mut().take(RECENT){*slot=true;}
 for index in ranked {
     if selected>=CAP{break;}
     if !included[index]{included[index]=true;selected+=1;}
 }
 for slot in included.iter_mut().skip(RECENT){
     if selected>=CAP{break;}
     if !*slot{*slot=true;selected+=1;}
 }
 candidates.into_iter().enumerate().filter_map(|(index,record)|
     included[index].then_some(record)).collect()
}

pub async fn prime_retrieval(state:&AppState,scope:&MemoryScope,query:&str,execution_id:Option<&str>){
 let version_key=adaptive_key(state,scope,query,execution_id);
 let weight=crate::engine::algorithms::choose_for_agent(
    state,"memory.retrieval",scope.agent_id.as_deref(),execution_id)
    .and_then(|algorithm|algorithm["parameters"]["failureWeight"].as_f64())
    .unwrap_or(1.12).clamp(1.0,2.0);
 let authorized=state.store.all(crate::kinds::memory::EXPERIENCE).into_iter()
    .filter(|r|r["status"]=="active"&&visible(r,scope)).collect::<Vec<_>>();
 let candidates=hybrid_prime_pool(query,authorized,weight);
 if candidates.is_empty(){return;}
 let documents=candidates.iter().map(|r|format!("{}\n{}\n{}",r["request"].as_str().unwrap_or(""),r["lesson"].as_str().unwrap_or(""),r["signature"].as_str().unwrap_or(""))).collect::<Vec<_>>();
 let(scores,_)=crate::engine::chat::hybrid_retrieval::scores(query,&documents).await;
 if scores.len()!=candidates.len()||scores.iter().all(|score|*score<=0.0){return;}

 let mut ranked=candidates.into_iter().zip(scores).map(|(r,score)|(score*if r["outcome"]=="failure"{weight}else{1.0},r["id"].as_str().unwrap_or("").to_string())).filter(|(_,id)|!id.is_empty()).collect::<Vec<_>>();
 ranked.sort_by(|a,b|b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
 let ids=ranked.into_iter().filter(|(score,_)|*score>0.0).take(32).map(|(_,id)|id).collect();
 // A case correction, revocation or database restore during the async
 // embedding request must not publish its stale ranking as current evidence.
 if adaptive_key(state,scope,query,execution_id)!=version_key{return;}
 let mut cache=adaptive_cache().lock().unwrap();
 if cache.len()>=4096{cache.clear();}
 cache.insert(version_key,ids);
}

/// Scope classification shared by the experience visibility helpers.
/// `Global` records bypass every check; `Partitioned` records live in the
/// caller's partition; `Outside` records are not visible to this scope.
enum RecordScope {
    Global,
    Partitioned,
    Outside,
}

fn classify(record: &Value, scope: &MemoryScope) -> RecordScope {
    if record["scope"].as_str() == Some("global") {
        return RecordScope::Global;
    }
    if record["partitionKey"].as_str() == Some(scope.partition_key.as_str()) {
        RecordScope::Partitioned
    } else {
        RecordScope::Outside
    }
}

pub(crate) fn visible(record: &Value, scope: &MemoryScope) -> bool {
    match classify(record, scope) {
        RecordScope::Global => true,
        RecordScope::Outside => false,
        RecordScope::Partitioned => {
            record["scope"].as_str() == Some("shared")
                || record[crate::fields::identity::AGENT_ID].as_str() == scope.agent_id.as_deref()
        }
    }
}

pub(crate) fn rule_visible(rule: &Value, scope: &MemoryScope) -> bool {
    match classify(rule, scope) {
        RecordScope::Global => true,
        RecordScope::Outside => false,
        RecordScope::Partitioned => match rule["scope"].as_str() {
            Some("shared") => true,
            Some("agent") => rule[crate::fields::identity::AGENT_ID].as_str() == scope.agent_id.as_deref(),
            _ => false,
        },
    }
}

/// Observable features used by LearnedMethod applicability predicates.
pub fn method_observation(
    state: &AppState,
    failed_tool: &str,
    failed_inputs: &Value,
    error: &str,
) -> Value {
    let mut path_state = serde_json::Map::new();
    for key in ["path", "cwd"] {
        let Some(value) = failed_inputs.get(key).and_then(Value::as_str) else {
            continue;
        };
        let path = if std::path::Path::new(value).is_absolute() {
            std::path::PathBuf::from(value)
        } else {
            state.config.workspace.join(value)
        };
        match std::fs::metadata(&path) {
            Ok(metadata) => {
                path_state.insert(key.to_string(), json!({
                    "exists": true,
                    "isDir": metadata.is_dir(),
                    "len": metadata.len(),
                }));
            }
            Err(_) => {
                path_state.insert(key.to_string(), json!({"exists": false}));
            }
        }
    }
    let mut entries = Vec::new();
    if let Ok(read_dir) = std::fs::read_dir(&state.config.workspace) {
        for entry in read_dir.flatten().take(64) {
            entries.push((
                entry.file_name().to_string_lossy().to_string(),
                entry.metadata().map(|meta| meta.len()).unwrap_or(0),
            ));
        }
    }
    entries.sort();
    json!({
        "tool": failed_tool,
        "arguments": failed_inputs,
        "error": error.chars().take(600).collect::<String>(),
        "failureClass": failure_class(error),
        "inputShape": input_shape(failed_inputs),
        "pathState": path_state,
        "environmentFingerprint": memory::stable_id(&[
            &json!(entries).to_string(),
            &json!(path_state).to_string(),
        ]),
    })
}

/// Three-valued applicability. Unknown is not applied as if it were True.
pub fn method_applicability(method: &Value, observation: &Value) -> &'static str {
    use crate::engine::program::{predicate_verdict, PredicateVerdict};
    let predicates = method["applicabilityPredicates"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if predicates.is_empty() {
        // Legacy rules match on their structured fields.
        let matches = method["applicability"]["failedTool"].as_str()
            == observation["tool"].as_str()
            && method["applicability"]["failureClass"].as_str()
                == observation["failureClass"].as_str()
            && method["applicability"]["failedInputShape"].as_str()
                == observation["inputShape"].as_str();
        return if matches { "true" } else { "false" };
    }
    let mut unknown = false;
    let resolved = json!({"observation": observation});
    for predicate in predicates {
        match predicate_verdict(&predicate, &resolved) {
            Ok(PredicateVerdict::True) => {}
            Ok(PredicateVerdict::False) => return "false",
            Ok(PredicateVerdict::Unknown) => unknown = true,
            Err(_) => unknown = true,
        }
    }
    if unknown { "unknown" } else { "true" }
}

#[allow(dead_code)] // retained for agent-private cases and direct tests
pub fn record(
    state: &AppState,
    scope: &MemoryScope,
    request: &str,
    outcome: &str,
    lesson: &str,
    avoid: &str,
    evidence_ids: &[String],
    tools: &[String],
    gaps: &[String],
) -> Option<Value> {
    record_with_scope(
        state, scope, request, outcome, lesson, avoid, evidence_ids, tools, gaps, "agent",
    )
}

/// Shared cases are visible to every agent in the same partition.
pub fn record_shared(
    state: &AppState,
    scope: &MemoryScope,
    request: &str,
    outcome: &str,
    lesson: &str,
    avoid: &str,
    evidence_ids: &[String],
    tools: &[String],
    gaps: &[String],
) -> Option<Value> {
    record_with_scope(
        state, scope, request, outcome, lesson, avoid, evidence_ids, tools, gaps, "shared",
    )
}

/// Global cases are visible in every partition (chat, room, channel).
pub fn record_global(
    state: &AppState,
    scope: &MemoryScope,
    request: &str,
    outcome: &str,
    lesson: &str,
    avoid: &str,
    evidence_ids: &[String],
    tools: &[String],
    gaps: &[String],
) -> Option<Value> {
    record_with_scope(
        state, scope, request, outcome, lesson, avoid, evidence_ids, tools, gaps, "global",
    )
}

#[allow(clippy::too_many_arguments)]
fn record_with_scope(
    state: &AppState,
    scope: &MemoryScope,
    request: &str,
    outcome: &str,
    lesson: &str,
    avoid: &str,
    evidence_ids: &[String],
    tools: &[String],
    gaps: &[String],
    scope_kind: &str,
) -> Option<Value> {
    let effective_scope = if scope_kind == "agent" && scope.agent_id.is_none() {
        "shared"
    } else {
        scope_kind
    };
    let request = request.trim().chars().take(2000).collect::<String>();
    let lesson = lesson.trim().chars().take(2000).collect::<String>();
    if request.is_empty() || lesson.is_empty() || !matches!(outcome, "success" | "failure") {
        return None;
    }
    let sig = signature(&request);
    let id = format!(
        "experience-{}",
        memory::stable_id(&[
            if effective_scope == "global" {
                "global"
            } else {
                scope.partition_key.as_str()
            },
            if effective_scope == "agent" {
                scope.agent_id.as_deref().unwrap_or("default")
            } else {
                effective_scope
            },
            &sig,
            outcome,
            &normalize(&lesson),
        ])
    );
    if let Some(mut existing) = state.store.get(crate::kinds::memory::EXPERIENCE, &id) {
        existing["occurrences"] = json!(existing["occurrences"].as_u64().unwrap_or(1) + 1);
        existing["lastSeenAt"] = json!(chrono::Utc::now().to_rfc3339());
        let merged = existing["evidenceMessageIds"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .chain(evidence_ids.iter().cloned().map(Value::String))
            .collect::<Vec<_>>();
        existing["evidenceMessageIds"] = json!(merged.into_iter().take(12).collect::<Vec<_>>());
        let saved = state.store.put(crate::kinds::memory::EXPERIENCE, &existing)?;
        state.bus.record(crate::kinds::memory::EXPERIENCE, &saved);
        return Some(saved);
    }
    let saved = state.store.put(crate::kinds::memory::EXPERIENCE,
        &json!({
            "id": id,
            "scope": effective_scope,
            "agentId": scope.agent_id,
            "partitionKey": scope.partition_key,
            "sessionId": scope.session_id,
            "signature": sig,
            "request": if effective_scope == "global" { sig.clone() } else { request },
            "outcome": outcome,
            "lesson": lesson,
            "avoid": avoid.chars().take(1000).collect::<String>(),
            "gaps": gaps.iter().take(8).cloned().collect::<Vec<_>>(),
            "tools": tools.iter().take(20).cloned().collect::<Vec<_>>(),
            "evidenceMessageIds": evidence_ids.iter().take(12).cloned().collect::<Vec<_>>(),
            "occurrences": 1,
            "uses": 0,
            "status": "active",
            "createdAt": chrono::Utc::now().to_rfc3339(),
            "lastSeenAt": chrono::Utc::now().to_rfc3339(),
        }),
    );
    if let Some(saved) = &saved {
        state.bus.record(crate::kinds::memory::EXPERIENCE, saved);
        state
            .store
            .audit("experience.recorded", json!({"id": saved["id"], "outcome": outcome}));
    }
    saved
}

/// Retrieves similar cases and bumps their usage counters.
#[allow(dead_code)]
pub fn retrieve(state: &AppState, scope: &MemoryScope, query: &str, limit: usize) -> Vec<Value> {
    retrieve_with_execution(state, scope, query, limit, None)
}


pub fn retrieve_with_execution(
    state: &AppState,
    scope: &MemoryScope,
    query: &str,
    limit: usize,
    execution_id: Option<&str>,
) -> Vec<Value> {
    let retrieval = crate::engine::algorithms::choose_for_agent(
        state,
        "memory.retrieval",
        scope.agent_id.as_deref(),
        execution_id,
    );
    let failure_boost = retrieval
        .as_ref()
        .and_then(|algorithm| algorithm["parameters"]["failureBoost"].as_f64())
        .unwrap_or(2.0);
    // `rank_authorized` ignores its kernel argument today (single local
    // hybrid ranker); the implementation string is consulted only through the
    // adaptive cache key, not here.
    let candidates=state.store.all(crate::kinds::memory::EXPERIENCE).into_iter().filter(|record|record["status"].as_str()==Some("active")&&visible(record,scope)).collect::<Vec<_>>();
    let ids=adaptive_cache().lock().unwrap().remove(&adaptive_key(state,scope,query,execution_id));
    let selected=if let Some(ids)=ids {
        let by_id=candidates.into_iter().map(|r|(r["id"].as_str().unwrap_or("").to_string(),r)).collect::<BTreeMap<_,_>>();
        ids.into_iter().filter_map(|id|by_id.get(&id).cloned()).take(limit.clamp(1,8)).collect()
    }else{rank_authorized(query,candidates,"local-semantic-hybrid-2026",failure_boost,limit)};
    // A case can be corrected, revoked or reused by another room between
    // ranking and prompt injection. Re-read and validate its scope under the
    // same SQLite write lock that increments usage; never return stale
    // unauthorized text or lose concurrent use counts.
    let mut admitted=Vec::with_capacity(selected.len());
    for record in &selected {
        let Some(id)=record["id"].as_str().filter(|id|!id.is_empty()) else{continue;};
        let initial=json!({"id":id});
        if let Ok(updated)=state.store.mutate_record("experience",id,initial,|current|{
            if current["status"]!="active"||!visible(current,scope){
                return Err("experience is no longer active or visible".into());
            }
            current["uses"]=json!(current["uses"].as_u64().unwrap_or(0).saturating_add(1));
            current["lastUsedAt"]=json!(chrono::Utc::now().to_rfc3339());
            Ok(Vec::new())
        }){
            admitted.push(updated);
        }
    }
    admitted
}

#[allow(dead_code)] // compatibility wrapper; snapshots use the manifest form
pub fn context_block(state: &AppState, scope: &MemoryScope, query: &str) -> Option<String> {
    context_block_with_manifest(state, scope, query).0
}

/// Same retrieval as `context_block`, plus the exact cases delivered to the
/// model so the selection snapshot can freeze their ids and revisions.
pub fn context_block_with_manifest(
    state: &AppState,
    scope: &MemoryScope,
    query: &str,
) -> (Option<String>, Vec<Value>) {
    context_block_with_manifest_at(state, scope, query, None)
}

pub fn context_block_with_manifest_at(
    state: &AppState,
    scope: &MemoryScope,
    query: &str,
    execution_id: Option<&str>,
) -> (Option<String>, Vec<Value>) {
    let algorithm = crate::engine::algorithms::choose_for_agent(
        state,
        "context.selection",
        scope.agent_id.as_deref(),
        execution_id,
    );
    let method_limit = algorithm
        .as_ref()
        .and_then(|item| item["parameters"]["methodLimit"].as_u64())
        .unwrap_or(3) as usize;
    let failure_boost = algorithm
        .as_ref()
        .and_then(|item| item["parameters"]["failureBoost"].as_f64())
        .unwrap_or(2.0);
    let mut cases = retrieve_with_execution(state, scope, query, 5, execution_id);
    if failure_boost > 1.0 {
        cases.sort_by(|a, b| {
            let score = |case: &Value| {
                if case["outcome"].as_str() == Some("failure") {
                    failure_boost
                } else {
                    1.0
                }
            };
            score(b)
                .partial_cmp(&score(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    let query_tokens = tokens(query);
    let observation = json!({"task": query});
    let mut methods = state
        .store
        .all(crate::kinds::memory::EXPERIENCE_RULE)
        .into_iter()
        .filter(|method| {
            rule_visible(method, scope)
                && method["status"].as_str() == Some("candidate")
                && method["supportingCases"].as_array().is_some_and(|v| !v.is_empty())
        })
        .filter_map(|method| {
            let verdict = method_applicability(&method, &observation);
            if verdict == "false" {
                return None;
            }
            let trigger = method["trigger"].as_str().unwrap_or("").to_lowercase();
            let overlap = query_tokens
                .iter()
                .filter(|token| trigger.contains(token.as_str()))
                .count();
            if verdict == "unknown" && overlap == 0 {
                return None;
            }
            Some((overlap, verdict, method))
        })
        .collect::<Vec<_>>();
    methods.sort_by(|a, b| b.0.cmp(&a.0));
    methods.truncate(method_limit.min(8));
    // Validated room conclusions are global assets. Rank them against the
    // current question so a busy room history does not crowd out the rest.
    let mut promoted = state
        .store
        .all(crate::kinds::memory::EXPERIENCE_PRINCIPLE)
        .into_iter()
        .filter(|principle| {
            principle["origin"].as_str() == Some("room_knowledge")
                && principle["status"].as_str() == Some("active")
        })
        .filter_map(|principle| {
            let text = principle["principle"].as_str().unwrap_or("").to_lowercase();
            let score = query_tokens
                .iter()
                .filter(|token| text.contains(token.as_str()))
                .count();
            (score > 0).then_some((score, principle))
        })
        .collect::<Vec<_>>();
    promoted.sort_by(|a, b| b.0.cmp(&a.0));
    promoted.truncate(3);
    if cases.is_empty() && methods.is_empty() && promoted.is_empty() {
        return (None, Vec::new());
    }
    let mut manifest = cases
        .iter()
        .map(|case| {
            let id = case["id"].as_str().unwrap_or("");
            json!({
                "kind": "experience",
                "id": id,
                "outcome": case["outcome"],
                "revision": memory::stable_id(&[
                    id,
                    case["signature"].as_str().unwrap_or(""),
                    case["lesson"].as_str().unwrap_or(""),
                    // Last use is observation telemetry, not a semantic
                    // edit. It must not invalidate a provider prompt prefix.
                ]),
            })
        })
        .collect::<Vec<_>>();
    let mut block = String::from("Similar past task cases (failure cases are warnings):");
    for case in &cases {
        let outcome = case["outcome"].as_str().unwrap_or("");
        let request = case["request"].as_str().unwrap_or("").chars().take(220).collect::<String>();
        let lesson = case["lesson"].as_str().unwrap_or("").chars().take(320).collect::<String>();
        let avoid = case["avoid"].as_str().unwrap_or("").chars().take(220).collect::<String>();
        block.push_str(&format!("\n- [{outcome}] task: {request}\n  lesson: {lesson}"));
        if !avoid.is_empty() {
            block.push_str("\n  avoid: ");
            block.push_str(&avoid);
        }
    }
    if !methods.is_empty() {
        block.push_str("\n\nConditional learned methods (apply only after checking the predicate):");
        for (_, verdict, method) in &methods {
            block.push_str(&format!(
                "\n- [{}] revision {}: use {} ({}) on `{}`; confidence {}",
                verdict,
                method["revision"].as_str().unwrap_or(""),
                method["intervention"]["tool"].as_str().unwrap_or(""),
                method["intervention"]["inputShape"].as_str().unwrap_or(""),
                method["trigger"].as_str().unwrap_or(""),
                method["confidence"].as_f64().unwrap_or(0.0),
            ));
            manifest.push(json!({
                "kind": "learned_method",
                "id": method["id"],
                "revision": method["revision"],
                "applicability": verdict,
            }));
        }
    }
    if !promoted.is_empty() {
        block.push_str("\n\nValidated knowledge from other rooms (model-agnostic):");
        for (_, principle) in &promoted {
            block.push_str(&format!(
                "\n- {} (confidence {:.2}; sources: {})",
                principle["principle"].as_str().unwrap_or(""),
                principle["confidence"].as_f64().unwrap_or(0.0),
                principle["supportingModels"]
                    .as_array()
                    .map(|models| models.iter().filter_map(|model| model.as_str()).collect::<Vec<_>>().join(", "))
                    .unwrap_or_default(),
            ));
            manifest.push(json!({
                "kind": "room_knowledge_global",
                "id": principle["id"],
                "revision": memory::stable_id(&[
                    principle["id"].as_str().unwrap_or(""),
                    principle["principle"].as_str().unwrap_or(""),
                    principle["updatedAt"].as_str().unwrap_or(""),
                ]),
            }));
        }
    }
    (Some(block), manifest)
}

/// A deliberately narrow, observable applicability feature. Unknown errors
/// stay unknown: they must not be generalized into a reusable rule.
/// Only a verified successful root attempt can contribute a supporting case.
/// The learned artifact is an observed *candidate* and never auto-executes.
pub fn learn_verified_adaptations(state: &AppState, execution: &Value) -> Vec<Value> {
    if execution["taskOutcome"].as_str() != Some("succeeded") {
        return Vec::new();
    }
    if execution["deterministicShortcut"].is_object() {
        return Vec::new();
    }
    if execution["effectSummary"]["unverifiedEffects"]
        .as_u64()
        .unwrap_or(0)
        > 0
    {
        return Vec::new();
    }
    let Some(execution_id) = execution["id"].as_str() else {
        return Vec::new();
    };
    let Some(session_id) = execution[crate::fields::identity::SESSION_ID].as_str() else {
        return Vec::new();
    };
    let scope = MemoryScope::for_session(&state.store, session_id, execution[crate::fields::identity::AGENT_ID].as_str());
    let mut saved_rules = Vec::new();
    for adaptation in execution["adaptations"].as_array().into_iter().flatten().take(20) {
        let Some(failed_tool) = adaptation["observation"]["tool"].as_str() else {
            continue;
        };
        let Some(kind) = adaptation["observation"]["actual"]
            .as_str().and_then(failure_class) else {
            continue;
        };
        let Some(failed_shape) = input_shape(&adaptation["observation"]["arguments"]) else {
            continue;
        };
        let Some(selected_tool) = adaptation["selected"]["tool"].as_str() else {
            continue;
        };
        let Some(selected_shape) = input_shape(&adaptation["selected"]["inputs"]) else {
            continue;
        };
        if !observed_success(&adaptation["result"]) {
            continue;
        }
        let id = format!("experience-rule-{}", memory::stable_id(&[
            &scope.partition_key, failed_tool, kind, &failed_shape,
            selected_tool, &selected_shape,
        ]));
        let before = adaptation["beforeObservation"].clone();
        let mut predicates = vec![
            json!({"type":"equals","from":"observation","path":"/tool","value":failed_tool}),
            json!({"type":"equals","from":"observation","path":"/failureClass","value":kind}),
            json!({"type":"equals","from":"observation","path":"/inputShape","value":failed_shape}),
        ];
        if let Some(paths) = before["pathState"].as_object() {
            for (key, state) in paths {
                if let Some(exists) = state["exists"].as_bool() {
                    predicates.push(json!({
                        "type":"equals",
                        "from":"observation",
                        "path": format!("/pathState/{key}/exists"),
                        "value": exists,
                    }));
                }
            }
        }
        let mut rule = state.store.get(crate::kinds::memory::EXPERIENCE_RULE, &id).unwrap_or_else(|| json!({
            "id": id,
            "scope": if scope.agent_id.is_some() { "agent" } else { "shared" },
            "agentId": scope.agent_id,
            "partitionKey": scope.partition_key,
            "status": "candidate",
            "evidenceGrade": "E1_observed",
            "applicabilityPredicates": predicates,
            "trigger": format!("{failed_tool} {kind}"),
            "applicability": {
                "failedTool": failed_tool,
                "failureClass": kind,
                "failedInputShape": failed_shape,
            },
            "intervention": {
                "tool": selected_tool,
                "inputShape": selected_shape,
                // Store the parameter *schema*, not old file contents, API
                // tokens, paths or other potentially private argument values.
            },
            "predictedEffects": adaptation["selected"]["evaluation"],
            "verificationChecks": adaptation["selected"]["expectedChecks"],
            "effectByEnvironment": {},
            "confidence": 0.4,
            "supportingCases": [],
            "supportingAgents": [],
            "counterexamples": [],
            "createdAt": chrono::Utc::now().to_rfc3339(),
        }));
        if !rule["applicabilityPredicates"].is_array() {
            rule["applicabilityPredicates"] = json!(predicates);
        }
        // Personal experience stays with its bot. Two different agents
        // independently supporting the same verified method promotes it to
        // shared, so the group benefits without trusting a single bot.
        if let Some(agent) = scope.agent_id.clone() {
            let mut agents = rule["supportingAgents"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            if !agents.iter().any(|value| value.as_str() == Some(agent.as_str())) {
                agents.push(json!(agent));
                agents.truncate(16);
            }
            rule["supportingAgents"] = json!(agents);
        }
        let distinct_agents = rule["supportingAgents"]
            .as_array()
            .map(|agents| {
                agents
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
            })
            .unwrap_or(0);
        let min_agents = crate::engine::algorithms::choose_for_agent(
            state,
            "multiagent.sharing",
            scope.agent_id.as_deref(),
            Some(execution_id),
        )
        .and_then(|algorithm| algorithm["parameters"]["minAgents"].as_u64())
        .unwrap_or(2) as usize;
        if distinct_agents >= min_agents.max(1) {
            rule["scope"] = json!("shared");
            rule[crate::fields::identity::AGENT_ID] = Value::Null;
            if rule["sharedAt"].is_null() {
                rule["sharedAt"] = json!(chrono::Utc::now().to_rfc3339());
            }
        }
        let environment = before["environmentFingerprint"]
            .as_str()
            .unwrap_or("unknown");
        rule["effectByEnvironment"][environment] = json!({
            "successes": rule["supportingCases"].as_array().map(Vec::len).unwrap_or(0) + 1,
            "failures": rule["counterexamples"].as_array().map(Vec::len).unwrap_or(0),
        });
        // One root task, not one agent/room speaker, counts as one case.
        let case_id = execution["taskId"].as_str().unwrap_or(execution_id);
        let mut supports = rule["supportingCases"].as_array().cloned().unwrap_or_default();
        if !supports.iter().any(|v| v.as_str() == Some(case_id)) {
            supports.push(json!(case_id));
            supports.truncate(24);
        }
        rule["supportingCases"] = json!(supports);
        rule["revision"] = json!(memory::stable_id(&[
            &id, &rule["supportingCases"].to_string(), &rule["counterexamples"].to_string(),
        ]));
        rule["updatedAt"] = json!(chrono::Utc::now().to_rfc3339());
        if let Some(saved) = state.store.put(crate::kinds::memory::EXPERIENCE_RULE, &rule) {
            state.bus.record(crate::kinds::memory::EXPERIENCE_RULE, &saved);
            let learning_id = format!(
                "learning-case-{}",
                memory::stable_id(&[execution_id, &id])
            );
            let learning_case = json!({
                "id": learning_id,
                "agentId": execution[crate::fields::identity::AGENT_ID],
                "taskId": case_id,
                "sourceMessageIds": [execution_id],
                "originalRequest": execution["request"],
                "previousBehavior": adaptation["observation"],
                "ownerCorrection": Value::Null,
                "expectedOutcome": "the selected tool succeeds",
                "observedOutcome": adaptation["result"],
                "failureHypotheses": adaptation["hypotheses"],
                "verifiedCause": adaptation["selected"]["evaluation"],
                "improvedMethod": saved["intervention"],
                "evidenceRefs": [execution_id, adaptation["id"]],
                "environmentFeatures": before,
                "scope": "shared",
                "partitionKey": scope.partition_key,
                "createdAt": chrono::Utc::now().to_rfc3339(),
            });
            state.store.put(crate::kinds::learning::LEARNING_CASE, &learning_case);
            rule["confidence"] = json!((
                1.0 + rule["supportingCases"].as_array().map(Vec::len).unwrap_or(0) as f64
            ) / (
                2.0 + rule["supportingCases"].as_array().map(Vec::len).unwrap_or(0) as f64
                    + rule["counterexamples"].as_array().map(Vec::len).unwrap_or(0) as f64
            ));
            state.store.put(crate::kinds::memory::EXPERIENCE_RULE, &rule);
            saved_rules.push(saved);
        }
    }
    saved_rules
}

/// True/False/Unknown applicability: this returns only True. Unclassified
/// errors are Unknown and never receive a suggested intervention.
#[allow(dead_code)]
pub fn matching_rules(
    state: &AppState,
    scope: &MemoryScope,
    failed_tool: &str,
    failed_inputs: &Value,
    error: &str,
    limit: usize,
) -> Vec<Value> {
    matching_rules_with_execution(
        state, scope, failed_tool, failed_inputs, error, limit, None,
    )
}

pub fn matching_rules_with_execution(
    state: &AppState,
    scope: &MemoryScope,
    failed_tool: &str,
    failed_inputs: &Value,
    error: &str,
    limit: usize,
    execution_id: Option<&str>,
) -> Vec<Value> {
    let observation = method_observation(state, failed_tool, failed_inputs, error);
    let probe_unknown = crate::engine::algorithms::choose_for_agent(
        state,
        "learning.applicability",
        scope.agent_id.as_deref(),
        execution_id,
    )
    .and_then(|algorithm| algorithm["implementation"].as_str().map(str::to_string))
    .as_deref()
        == Some("probe-unknown");
    let mut rules = state
        .store
        .all(crate::kinds::memory::EXPERIENCE_RULE)
        .into_iter()
        .filter_map(|rule| {
            if !rule_visible(&rule, scope)
                || rule["status"].as_str() != Some("candidate")
                || !rule["supportingCases"].as_array().is_some_and(|v| !v.is_empty())
            {
                return None;
            }
            let has_predicates = rule["applicabilityPredicates"]
                .as_array()
                .is_some_and(|v| !v.is_empty());
            if !has_predicates
                && !rule["counterexamples"].as_array().is_some_and(Vec::is_empty)
            {
                return None;
            }
            let mut verdict = method_applicability(&rule, &observation);
            let mut probed = observation.clone();
            let mut probe_applied = false;
            if verdict == "unknown" && probe_unknown {
                let (next, resolved) = probe_rule_observation(state, &rule, &observation);
                probed = next;
                probe_applied = true;
                if resolved {
                    verdict = "true";
                }
            }
            if verdict != "true" {
                return None;
            }
            let mut rule = rule;
            rule["applicabilityVerdict"] = json!(verdict);
            rule["probeApplied"] = json!(probe_applied);
            rule["observation"] = probed;
            Some(rule)
        })
        .collect::<Vec<_>>();
    rules.sort_by(|a, b| {
        b["supportingCases"]
            .as_array()
            .map(Vec::len)
            .unwrap_or(0)
            .cmp(&a["supportingCases"].as_array().map(Vec::len).unwrap_or(0))
            .then_with(|| a["id"].as_str().cmp(&b["id"].as_str()))
    });
    rules.truncate(limit.min(5));
    rules
}

/// Performs the observation a probe-unknown rule asked for. Currently this
/// observes path existence for the fields named in its applicability
/// predicates; the rule is then re-evaluated against that observation.
fn probe_rule_observation(
    state: &AppState,
    rule: &Value,
    observation: &Value,
) -> (Value, bool) {
    let mut next = observation.clone();
    if !next["pathState"].is_object() {
        next["pathState"] = json!({});
    }
    for predicate in rule["applicabilityPredicates"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let Some(path) = predicate["path"].as_str() else {
            continue;
        };
        let Some(rest) = path.strip_prefix("/pathState/") else {
            continue;
        };
        let key = rest.split('/').next().unwrap_or("");
        let Some(value) = observation["arguments"][key].as_str() else {
            continue;
        };
        let target = if std::path::Path::new(value).is_absolute() {
            std::path::PathBuf::from(value)
        } else {
            state.config.workspace.join(value)
        };
        match std::fs::metadata(&target) {
            Ok(metadata) => {
                next["pathState"][key] = json!({
                    "exists": true,
                    "isDir": metadata.is_dir(),
                    "len": metadata.len(),
                });
            }
            Err(_) => {
                next["pathState"][key] = json!({"exists": false});
            }
        }
    }
    let verdict = method_applicability(rule, &next);
    (next, verdict == "true")
}

/// An independently observed failure of the same intervention shape is a
/// counterexample. Merely consulting a rule is not itself failure evidence.
pub fn record_rule_counterexamples(
    state: &AppState,
    considered: &[Value],
    selected: &Value,
    result: &Value,
    execution_id: &str,
) {
    if !observed_failure(result) {
        return;
    }
    let agent_id = state
        .store
        .get(crate::kinds::execution::EXECUTION, execution_id)
        .and_then(|execution| execution[crate::fields::identity::AGENT_ID].as_str().map(str::to_string));
    let mode = crate::engine::algorithms::choose_for_agent(
        state,
        "learning.counterexample",
        agent_id.as_deref(),
        Some(execution_id),
    )
    .and_then(|algorithm| algorithm["implementation"].as_str().map(str::to_string))
    .unwrap_or_else(|| "narrow".into());
    if mode == "disable" {
        crate::engine::algorithms::mark_signal(
            state, execution_id, "learning.counterexample", true,
        );
        return;
    }
    let mut changed = false;
    for hint in considered {
        let Some(id) = hint["id"].as_str() else { continue };
        let Some(mut rule) = state.store.get(crate::kinds::memory::EXPERIENCE_RULE, id) else { continue };
        if rule["intervention"]["tool"] != selected["tool"]
            || rule["intervention"]["inputShape"].as_str()
                != input_shape(&selected["inputs"]).as_deref() {
            continue;
        }
        let mut examples = rule["counterexamples"].as_array().cloned().unwrap_or_default();
        if !examples.iter().any(|v| v.as_str() == Some(execution_id)) {
            examples.push(json!(execution_id));
            examples.truncate(24);
        }
        rule["counterexamples"] = json!(examples);
        // Narrow, do not discard: exclude the exact observed environment and
        // keep the method available where the failure was not reproduced.
        let mut narrowed = false;
        if let Some(execution) = state.store.get(crate::kinds::execution::EXECUTION, execution_id) {
            if let Some(fingerprint) = execution["lastAdaptation"]["environmentFingerprint"]
                .as_str()
                .or_else(|| execution["adaptationCheckpoint"]["environmentFingerprint"].as_str())
            {
                let mut predicates = rule["applicabilityPredicates"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let already = predicates.iter().any(|predicate| {
                    predicate["type"].as_str() == Some("not")
                        && predicate["predicate"]["path"].as_str()
                            == Some("/environmentFingerprint")
                });
                if !already {
                    predicates.push(json!({
                        "type":"not",
                        "predicate": {
                            "type":"equals",
                            "from":"observation",
                            "path":"/environmentFingerprint",
                            "value": fingerprint,
                        }
                    }));
                    rule["applicabilityPredicates"] = json!(predicates);
                    narrowed = true;
                }
            }
        }
        if !narrowed || mode == "hold" {
            // No observable environment difference is available, or the
            // selected algorithm holds instead of narrowing. Keep the method
            // as an unresolved hypothesis rather than applying it.
            rule["status"] = json!("needs_split");
        }
        rule["revision"] = json!(memory::stable_id(&[
            id, &rule["supportingCases"].to_string(), &rule["counterexamples"].to_string()
        ]));
        rule["updatedAt"] = json!(chrono::Utc::now().to_rfc3339());
        if let Some(saved) = state.store.put(crate::kinds::memory::EXPERIENCE_RULE, &rule) {
            state.bus.record(crate::kinds::memory::EXPERIENCE_RULE, &saved);
            changed = true;
        }
    }
    crate::engine::algorithms::mark_signal(
        state,
        execution_id,
        "learning.counterexample",
        changed,
    );
}

/// Merges duplicates and archives the least useful cases. Called by the
/// learning worker so the bank does not grow without bound.
pub fn consolidate(state: &AppState) -> Value {
    // Group every active experience before choosing a representative, so the
    // result cannot depend on the order `all()` happened to return rows in.
    let mut groups: HashMap<String, Vec<Value>> = HashMap::new();
    for record in state.store.all(crate::kinds::memory::EXPERIENCE) {
        if record["status"].as_str() != Some("active") {
            continue;
        }
        let key = format!(
            "{}:{}:{}:{}:{}",
            record["partitionKey"].as_str().unwrap_or(""),
            match record["scope"].as_str() {
                Some(scope) if scope == "shared" || scope == "global" => scope,
                _ => record[crate::fields::identity::AGENT_ID].as_str().unwrap_or("default"),
            },
            record["signature"].as_str().unwrap_or(""),
            record["outcome"].as_str().unwrap_or(""),
            // A different lesson is a different solution, not a duplicate.
            record["lesson"].as_str().unwrap_or("").trim()
        );
        groups.entry(key).or_default().push(record);
    }
    let mut archived = 0usize;
    for (_, mut group) in groups {
        group.sort_by(|a, b| {
            b["occurrences"]
                .as_u64()
                .unwrap_or(1)
                .cmp(&a["occurrences"].as_u64().unwrap_or(1))
                .then_with(|| {
                    b["lastSeenAt"]
                        .as_str()
                        .unwrap_or("")
                        .cmp(a["lastSeenAt"].as_str().unwrap_or(""))
                })
                .then_with(|| {
                    a["id"]
                        .as_str()
                        .unwrap_or("")
                        .cmp(b["id"].as_str().unwrap_or(""))
                })
        });
        for record in group.into_iter().skip(1) {
            if let Some(mut old) = state
                .store
                .get(crate::kinds::memory::EXPERIENCE, record["id"].as_str().unwrap_or(""))
            {
                old["status"] = json!("archived");
                old["archivedAt"] = json!(chrono::Utc::now().to_rfc3339());
                state.store.put(crate::kinds::memory::EXPERIENCE, &old);
                archived += 1;
            }
        }
    }
    let mut active = state
        .store
        .all(crate::kinds::memory::EXPERIENCE)
        .into_iter()
        .filter(|record| record["status"] == "active")
        .collect::<Vec<_>>();
    active.sort_by(|a, b| {
        b["occurrences"].as_u64().unwrap_or(0)
            .cmp(&a["occurrences"].as_u64().unwrap_or(0))
            .then_with(|| {
                b["lastSeenAt"].as_str().unwrap_or("").cmp(a["lastSeenAt"].as_str().unwrap_or(""))
            })
    });
    for record in active.into_iter().skip(300) {
        if let Some(mut old) = state.store.get(crate::kinds::memory::EXPERIENCE, record["id"].as_str().unwrap_or("")) {
            old["status"] = json!("archived");
            old["archivedAt"] = json!(chrono::Utc::now().to_rfc3339());
            state.store.put(crate::kinds::memory::EXPERIENCE, &old);
            archived += 1;
        }
    }
    json!({ "archived": archived })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;

    fn state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-exp-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let store = Store::open(&config.db_path()).unwrap();
        let vault = Vault::open(&config.key_path());
        let state = AppState::new(config, store, vault);
        state.store.put(crate::kinds::session::SESSION, &json!({"id":"s","agentId":"a"}));
        (state, dir)
    }

    #[test]
    fn experience_rank_cache_key_is_versioned_and_not_changed_by_read_counters(){
        let (state,dir)=state();
        let scope=MemoryScope::for_session(&state.store,"s",Some("a"));
        let original=adaptive_key(&state,&scope,"SQLite database",None);
        state.store.put(crate::kinds::memory::EXPERIENCE,&json!({"id":"case","status":"active",
            "scope":"agent","agentId":"a","partitionKey":scope.partition_key,
            "request":"SQLite database","lesson":"WAL checkpoint"})).unwrap();
        let inserted=adaptive_key(&state,&scope,"SQLite database",None);
        assert_ne!(original,inserted);
        let mut used=state.store.get(crate::kinds::memory::EXPERIENCE,"case").unwrap();
        used["uses"]=json!(2);
        used["lastUsedAt"]=json!("2026-11-30T01:00:00Z");
        state.store.put(crate::kinds::memory::EXPERIENCE,&used).unwrap();
        assert_eq!(adaptive_key(&state,&scope,"SQLite database",None),inserted);
        used["lesson"]=json!("Verified checkpoint protocol");
        state.store.put(crate::kinds::memory::EXPERIENCE,&used).unwrap();
        assert_ne!(adaptive_key(&state,&scope,"SQLite database",None),inserted);
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn concurrent_experience_uses_are_atomic_and_scope_scoped(){
        let (state,dir)=state();
        let scope=MemoryScope::for_session(&state.store,"s",Some("a"));
        state.store.put(crate::kinds::memory::EXPERIENCE,&json!({"id":"reused-case",
            "status":"active","scope":"agent","agentId":"a",
            "partitionKey":scope.partition_key,
            "request":"SQLite WAL 복구","signature":"sqlite wal",
            "lesson":"WAL 복구 검사","outcome":"failure","uses":0})).unwrap();
        std::thread::scope(|threads|{
            for _ in 0..16{
                threads.spawn(||{
                    let selected=retrieve_with_execution(
                        &state,&scope,"SQLite WAL 복구",1,None);
                    assert_eq!(selected.len(),1);
                    assert_eq!(selected[0]["id"],"reused-case");
                });
            }
        });
        assert_eq!(state.store.get(crate::kinds::memory::EXPERIENCE,"reused-case").unwrap()["uses"],16);
        let other=MemoryScope::for_session(&state.store,"s",Some("b"));
        assert!(retrieve_with_execution(&state,&other,"SQLite WAL 복구",1,None).is_empty());
        assert_eq!(state.store.get(crate::kinds::memory::EXPERIENCE,"reused-case").unwrap()["uses"],16,
            "an unauthorized agent must not increment another actor's cases");
        let mut revoked=state.store.get(crate::kinds::memory::EXPERIENCE,"reused-case").unwrap();
        revoked["status"]=json!("superseded");
        state.store.put(crate::kinds::memory::EXPERIENCE,&revoked).unwrap();
        assert!(retrieve_with_execution(&state,&scope,"SQLite WAL 복구",1,None).is_empty());
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn old_specific_incident_is_considered_after_400_newer_memories(){
        let (state,dir)=state();
        let scope=MemoryScope::for_session(&state.store,"s",Some("a"));
        let mut records=Vec::new();
        for index in 0..400{
            records.push(json!({"id":format!("recent-{index}"),
                "request":"일반 보고서 작성","lesson":"문서 도구 호출",
                "status":"active","scope":"agent","agentId":"a",
                "partitionKey":scope.partition_key,"outcome":"success"}));
        }
        records.push(json!({"id":"old-important",
            "request":"Windows SQLite WAL 충돌 복구",
            "lesson":"데이터베이스 잠금 이후 WAL 체크포인트 동기화",
            "status":"active","scope":"agent","agentId":"a",
            "partitionKey":scope.partition_key,"outcome":"failure"}));
        let pool=hybrid_prime_pool("SQLite WAL 충돌 복구",records.clone(),1.12);
        assert_eq!(pool.len(),256);
        assert!(pool.iter().any(|row|row["id"]=="old-important"));
        assert!(pool.iter().any(|row|row["id"]=="recent-223"));
        assert!(!pool.iter().any(|row|row["id"]=="recent-399"));
        assert_eq!(hybrid_prime_pool("unrelated",records.clone(),1.12).len(),256);
        let other=MemoryScope::for_session(&state.store,"s",Some("b"));
        let private=records.into_iter().filter(|row|visible(row,&other)).collect();
        assert!(hybrid_prime_pool("SQLite WAL 충돌 복구",private,1.12).is_empty());
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn records_dedupes_and_retrieves_similar_cases() {
        let (state, dir) = state();
        let scope = MemoryScope::for_session(&state.store, "s", Some("a"));
        let first = record(
            &state, &scope, "README.md 파일을 만들어줘", "failure",
            "파일을 만들지 않고 말로만 완료했다", "도구 호출 없이 완료 선언하지 말 것",
            &["m1".into()], &["workspace_write".into()], &["file_changed".into()],
        ).unwrap();
        record(
            &state, &scope, "README.md 파일을 만들어줘", "failure",
            "파일을 만들지 않고 말로만 완료했다", "도구 호출 없이 완료 선언하지 말 것",
            &["m2".into()], &[], &[],
        ).unwrap();
        let stored = state.store.get(crate::kinds::memory::EXPERIENCE, first["id"].as_str().unwrap()).unwrap();
        assert_eq!(stored["occurrences"], 2);
        let cases = retrieve(&state, &scope, "README.md 파일 작성", 5);
        assert_eq!(cases.len(), 1);
        assert!(context_block(&state, &scope, "README.md 파일 작성")
            .unwrap()
            .contains("말로만"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn scopes_do_not_leak_between_agents() {
        let (state, dir) = state();
        state.store.put(crate::kinds::session::SESSION, &json!({"id":"t","agentId":"b"}));
        let a = MemoryScope::for_session(&state.store, "s", Some("a"));
        let b = MemoryScope::for_session(&state.store, "t", Some("b"));
        record(&state, &a, "파일 작성", "success", "A의 절차", "", &[], &[], &[]).unwrap();
        assert!(retrieve(&state, &b, "파일 작성", 5).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn shared_cases_reach_other_agents() {
        let (state, dir) = state();
        state.store.put(crate::kinds::session::SESSION, &json!({"id":"t","agentId":"b"}));
        let a = MemoryScope::for_session(&state.store, "s", Some("a"));
        let b = MemoryScope::for_session(&state.store, "t", Some("b"));
        record_shared(
            &state, &a, "파일 작성", "success", "공유 절차를 재사용한다", "", &[], &[], &[],
        )
        .unwrap();
        assert!(!retrieve(&state, &b, "파일 작성", 5).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn two_agents_supporting_a_method_share_it_with_the_group() {
        let (state, dir) = state();
        let attempt = |agent: &str, id: &str| json!({
            "id": id, "sessionId": "s", "agentId": agent, "taskOutcome": "succeeded",
            "adaptations":[{
                "observation":{"kind":"tool_failure","tool":"workspace_read",
                    "arguments":{"path":"first.txt"},"actual":"file not found"},
                "selected":{"tool":"workspace_write",
                    "inputs":{"path":"first.txt","content":"created"}},
                "result":{"success":true}
            }]
        });
        learn_verified_adaptations(&state, &attempt("agent-a", "run-a"));
        let a_scope = MemoryScope::for_session(&state.store, "s", Some("agent-a"));
        let b_scope = MemoryScope::for_session(&state.store, "s", Some("agent-b"));
        assert!(matching_rules(&state, &b_scope, "workspace_read",
            &json!({"path":"second.txt"}), "no such file or directory", 3).is_empty());
        learn_verified_adaptations(&state, &attempt("agent-b", "run-b"));
        let shared = matching_rules(&state, &b_scope, "workspace_read",
            &json!({"path":"second.txt"}), "no such file or directory", 3);
        assert_eq!(shared.len(), 1, "{shared:?}");
        assert_eq!(shared[0]["scope"], "shared");
        let c_scope = MemoryScope::for_session(&state.store, "s", Some("agent-c"));
        assert_eq!(matching_rules(&state, &c_scope, "workspace_read",
            &json!({"path":"second.txt"}), "no such file or directory", 3).len(), 1);
        let _ = a_scope;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sharing_threshold_algorithm_controls_cross_agent_promotion() {
        let (state, dir) = state();
        crate::engine::algorithms::seed(&state);
        let three = state
            .store
            .all(crate::kinds::improvement::ALGORITHM)
            .into_iter()
            .find(|algorithm| algorithm["implementation"] == "three-agents")
            .unwrap();
        crate::engine::algorithms::activate(&state, three["id"].as_str().unwrap()).unwrap();
        let attempt = |agent: &str, id: &str| json!({
            "id": id, "sessionId": "s", "agentId": agent, "taskOutcome": "succeeded",
            "adaptations":[{
                "observation":{"kind":"tool_failure","tool":"workspace_read",
                    "arguments":{"path":"first.txt"},"actual":"file not found"},
                "selected":{"tool":"workspace_write",
                    "inputs":{"path":"first.txt","content":"created"}},
                "result":{"success":true}
            }]
        });
        for (agent, id) in [("agent-a","r1"), ("agent-b","r2")] {
            learn_verified_adaptations(&state, &attempt(agent, id));
        }
        let third = MemoryScope::for_session(&state.store, "s", Some("agent-c"));
        assert!(matching_rules(&state, &third, "workspace_read",
            &json!({"path":"second.txt"}), "no such file or directory", 3).is_empty());
        learn_verified_adaptations(&state, &attempt("agent-c", "r3"));
        assert_eq!(matching_rules(&state, &third, "workspace_read",
            &json!({"path":"second.txt"}), "no such file or directory", 3).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn consolidation_archives_duplicate_cases() {
        let (state, dir) = state();
        let scope = MemoryScope::for_session(&state.store, "s", Some("a"));
        let base = state.store.put(crate::kinds::memory::EXPERIENCE, &json!({
            "id":"e1","scope":"shared","partitionKey":scope.partition_key,
            "agentId":"a","signature":"same task","outcome":"failure","request":"same task",
            "lesson":"same lesson","occurrences":5,"status":"active","lastSeenAt":"2026-01-01"
        })).unwrap();
        state.store.put(crate::kinds::memory::EXPERIENCE, &json!({
            "id":"e2","scope":"shared","partitionKey":scope.partition_key,
            "agentId":"a","signature":"same task","outcome":"failure","request":"same task",
            "lesson":"same lesson","occurrences":1,"status":"active","lastSeenAt":"2026-01-02"
        })).unwrap();
        consolidate(&state);
        assert_eq!(state.store.get(crate::kinds::memory::EXPERIENCE, base["id"].as_str().unwrap()).unwrap()["status"], "active");
        assert_eq!(state.store.get(crate::kinds::memory::EXPERIENCE, "e2").unwrap()["status"], "archived");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn consolidation_is_independent_of_read_order() {
        let (state, dir) = state();
        let scope = MemoryScope::for_session(&state.store, "s", Some("a"));
        let case = |id: &str, occurrences: u64, last: &str| json!({
            "id":id,"scope":"shared","partitionKey":scope.partition_key,
            "agentId":"a","signature":"same task","outcome":"failure","request":"same task",
            "lesson":"same lesson","occurrences":occurrences,"status":"active","lastSeenAt":last
        });
        // Insert the weaker case first: the previous implementation kept it
        // active when the stronger case arrived later.
        state.store.put(crate::kinds::memory::EXPERIENCE, &case("weaker", 1, "2026-01-02")).unwrap();
        state.store.put(crate::kinds::memory::EXPERIENCE, &case("stronger", 5, "2026-01-01")).unwrap();
        consolidate(&state);
        assert_eq!(state.store.get(crate::kinds::memory::EXPERIENCE,"stronger").unwrap()["status"], "active");
        assert_eq!(state.store.get(crate::kinds::memory::EXPERIENCE,"weaker").unwrap()["status"], "archived");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn verified_intervention_is_conditionally_reused_and_counterexamples_exclude_it() {
        let (state, dir) = state();
        let attempt = json!({
            "id":"verified-run","sessionId":"s","agentId":"a","taskOutcome":"succeeded",
            "adaptations":[{
                "observation":{"kind":"tool_failure","tool":"workspace_read",
                    "arguments":{"path":"first.txt"},"actual":"file not found"},
                "selected":{"tool":"workspace_write",
                    "inputs":{"path":"first.txt","content":"created"}},
                "result":{"success":true}
            }]
        });
        let created = learn_verified_adaptations(&state, &attempt);
        assert_eq!(created.len(), 1);
        let scope = MemoryScope::for_session(&state.store, "s", Some("a"));
        let matched = matching_rules(&state, &scope, "workspace_read",
            &json!({"path":"second.txt"}), "no such file or directory", 3);
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0]["id"], created[0]["id"]);
        assert!(matching_rules(&state, &scope, "workspace_read",
            &json!({"path":"second.txt"}), "permission denied", 3).is_empty());
        assert!(matching_rules(&state, &scope, "workspace_read",
            &json!({"different":"second.txt"}), "file not found", 3).is_empty());
        // The same observed outcome is not counted as independent evidence.
        let again = learn_verified_adaptations(&state, &attempt);
        assert_eq!(again[0]["supportingCases"].as_array().unwrap().len(), 1);
        state.store.put(crate::kinds::session::SESSION, &json!({
            "id":"another","agentId":"b",
            "channelContext":{"transport":"discord","connectionId":"bot","guildId":"g","channelId":"c"}
        }));
        let foreign = MemoryScope::for_session(&state.store, "another", Some("b"));
        assert!(matching_rules(&state, &foreign, "workspace_read",
            &json!({"path":"second.txt"}), "file not found", 3).is_empty());
        record_rule_counterexamples(&state, &matched,
            &json!({"tool":"workspace_write",
                "inputs":{"path":"other.txt","content":"failed"}}),
            &json!({"error":"permission denied"}), "other-run");
        assert!(matching_rules(&state, &scope, "workspace_read",
            &json!({"path":"second.txt"}), "file not found", 3).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unverified_or_unknown_failures_never_become_reusable_rules() {
        let (state, dir) = state();
        let attempt = json!({
            "id":"incomplete","sessionId":"s","agentId":"a","taskOutcome":"answered_unverified",
            "adaptations":[{
                "observation":{"tool":"workspace_read","arguments":{"path":"a"},"actual":"file not found"},
                "selected":{"tool":"workspace_write","inputs":{"path":"a","content":"x"}},
                "result":{"success":true}
            }]
        });
        assert!(learn_verified_adaptations(&state, &attempt).is_empty());
        let mut passed = attempt.clone();
        passed["taskOutcome"] = json!("succeeded");
        passed["adaptations"][0]["observation"]["actual"] = json!("unexpected failure");
        assert!(learn_verified_adaptations(&state, &passed).is_empty());
        passed["adaptations"][0]["observation"]["actual"] = json!("file not found");
        passed["adaptations"][0]["result"] = json!({"outcomeUnknown":true});
        assert!(learn_verified_adaptations(&state, &passed).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn global_cases_cross_partitions_and_agents() {
        let (state, dir) = state();
        state.store.put(crate::kinds::session::SESSION,
            &json!({
                "id":"d","agentId":"b",
                "channelContext":{"transport":"discord","connectionId":"bot","guildId":"g","channelId":"c"}
            }),
        );
        let local = MemoryScope::for_session(&state.store, "s", Some("a"));
        let discord = MemoryScope::for_session(&state.store, "d", Some("b"));
        record_global(
            &state, &local, "파일 작성", "failure", "전역 교훈을 재사용한다", "", &[], &[], &[],
        )
        .unwrap();
        assert!(!retrieve(&state, &discord, "파일 작성", 5).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Characterization: pins the exact visibility matrix of the experience
    /// scope helpers so the upcoming dedup refactor cannot silently change
    /// semantics. `visible` is permissive on unknown scopes (falls back to
    /// agentId); `rule_visible` is fail-closed on them. Both are pure.
    #[test]
    fn visible_and_rule_visible_matrix_is_pinned() {
        let scope = MemoryScope {
            session_id: "s".into(),
            agent_id: Some("a".into()),
            partition_key: "local".into(),
        };

        // global bypasses partition and agent checks entirely.
        assert!(visible(&json!({"scope": "global", "partitionKey": "other"}), &scope));
        assert!(rule_visible(&json!({"scope": "global", "partitionKey": "other"}), &scope));

        // shared inside the partition reaches any agent.
        assert!(visible(&json!({"scope": "shared", "partitionKey": "local"}), &scope));
        assert!(rule_visible(&json!({"scope": "shared", "partitionKey": "local"}), &scope));

        // partition mismatch blocks everything except global.
        assert!(!visible(&json!({"scope": "shared", "partitionKey": "other"}), &scope));
        assert!(!rule_visible(&json!({"scope": "shared", "partitionKey": "other"}), &scope));

        // agent scope matches on agentId only.
        assert!(visible(&json!({"scope": "agent", "partitionKey": "local", "agentId": "a"}), &scope));
        assert!(rule_visible(&json!({"scope": "agent", "partitionKey": "local", "agentId": "a"}), &scope));
        assert!(!visible(&json!({"scope": "agent", "partitionKey": "local", "agentId": "b"}), &scope));
        assert!(!rule_visible(&json!({"scope": "agent", "partitionKey": "local", "agentId": "b"}), &scope));

        // a record without partitionKey is never visible in experience scope.
        assert!(!visible(&json!({"scope": "shared"}), &scope));
        assert!(!rule_visible(&json!({"scope": "shared"}), &scope));

        // deliberate divergence: unknown scope values fall back to agentId in
        // `visible`, but `rule_visible` stays fail-closed.
        assert!(visible(&json!({"scope": "session", "partitionKey": "local", "agentId": "a"}), &scope));
        assert!(!rule_visible(&json!({"scope": "session", "partitionKey": "local", "agentId": "a"}), &scope));
        assert!(!visible(&json!({"scope": "session", "partitionKey": "local", "agentId": "b"}), &scope));
        assert!(!rule_visible(&json!({"scope": "session", "partitionKey": "local", "agentId": "b"}), &scope));
    }
}


#[cfg(test)]
mod hybrid_retrieval_tests {
    use super::*;
    use crate::{config::Config, db::Store, vault::Vault};

    #[test]
    fn korean_spacing_lexical_fallback_finds_compact_terms_without_an_llm() {
        let dir = std::env::temp_dir()
            .join(format!("dominion-hybrid-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = Config {port:0, data_dir:dir.clone(),
            web_dir:dir.join("web"), workspace:dir.clone()};
        let store = Store::open(&config.db_path()).unwrap();
        let vault = Vault::open(&config.key_path());
        let state = AppState::new(config, store, vault);
        state.store.put(crate::kinds::session::SESSION, &json!({"id":"hybrid-session","agentId":"agent-a"}));
        let scope = MemoryScope::for_session(&state.store, "hybrid-session", Some("agent-a"));
        state.store.put(crate::kinds::memory::EXPERIENCE, &json!({
            "id":"hybrid-1","status":"active","scope":"agent",
            "partitionKey":scope.partition_key,"agentId":"agent-a",
            "request":"데이터 베이스 백업", "signature":"데이터 베이스 백업",
            "lesson":"백업 파일을 검증한다","outcome":"success","occurrences":1
        }));
        state.store.put(crate::kinds::memory::EXPERIENCE, &json!({
            "id":"hybrid-2","status":"active","scope":"agent",
            "partitionKey":scope.partition_key,"agentId":"agent-a",
            "request":"비디오 렌더링", "signature":"비디오 렌더링",
            "lesson":"프레임 레이트 확인","outcome":"failure","occurrences":5
        }));
        crate::engine::algorithms::seed(&state);
        for mut item in state.store.all(crate::kinds::improvement::ALGORITHM) {
            if item["kind"] == "memory.retrieval" {
                item["status"] = json!("disabled");
                state.store.put(crate::kinds::improvement::ALGORITHM, &item);
            }
        }
        state.store.put(crate::kinds::improvement::ALGORITHM, &json!({
            "id":"local-semantic-hybrid-test","kind":"memory.retrieval",
            "status":"active","revision":"local-semantic-hybrid-test",
            "implementation":"local-semantic-hybrid-2026","parameters":{"failureWeight":1.12}
        }));
        let matches = retrieve(&state, &scope, "데이터베이스", 5);
        assert_eq!(matches.len(), 1, "{matches:?}");
        assert_eq!(matches[0]["id"], "hybrid-1");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod probe_tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;

    fn state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-probe-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let store = Store::open(&config.db_path()).unwrap();
        let vault = Vault::open(&config.key_path());
        let state = AppState::new(config, store, vault);
        state.store.put(crate::kinds::session::SESSION, &json!({"id":"s","agentId":"a"}));
        (state, dir)
    }

    #[test]
    fn probe_unknown_actually_observes_before_applying_the_method() {
        let (state, dir) = state();
        crate::engine::algorithms::seed(&state);
        let probe = state
            .store
            .all(crate::kinds::improvement::ALGORITHM)
            .into_iter()
            .find(|algorithm| algorithm["implementation"] == "probe-unknown")
            .unwrap();
        crate::engine::algorithms::activate(&state, probe["id"].as_str().unwrap()).unwrap();
        let scope = MemoryScope::for_session(&state.store, "s", Some("a"));
        state.store.put(crate::kinds::memory::EXPERIENCE_RULE,
            &json!({
                "id":"rule-probe",
                "scope":"agent",
                "agentId":"a",
                "partitionKey":scope.partition_key,
                "status":"candidate",
                "applicabilityPredicates":[
                    {"type":"equals","from":"observation","path":"/tool","value":"workspace_read"},
                    {"type":"equals","from":"observation","path":"/failureClass","value":"not_found"},
                    {"type":"equals","from":"observation","path":"/inputShape","value":"alternate,path"},
                    {"type":"equals","from":"observation","path":"/pathState/alternate/exists","value":false}
                ],
                "intervention":{"tool":"workspace_write","inputShape":"content,path"},
                "supportingCases":["case-1"],
                "counterexamples":[]
            }),
        );
        let matched = matching_rules(
            &state,
            &scope,
            "workspace_read",
            &json!({"path":"target.txt","alternate":"target.txt"}),
            "no such file or directory",
            3,
        );
        assert_eq!(matched.len(), 1, "{matched:?}");
        assert_eq!(matched[0]["probeApplied"], true);
        assert_eq!(matched[0]["observation"]["pathState"]["alternate"]["exists"], false);

        std::fs::write(dir.join("target.txt"), "now exists").unwrap();
        let after = matching_rules(
            &state,
            &scope,
            "workspace_read",
            &json!({"path":"target.txt","alternate":"target.txt"}),
            "no such file or directory",
            3,
        );
        assert!(after.is_empty(), "probe did not use the real file state: {after:?}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
