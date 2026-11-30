//! retrieval — memory boundary with independently replaceable behavior.
use super::*;

pub fn retrieve(store: &Store, scope: &MemoryScope, query: &str, limit: usize) -> Vec<Value> {
    let algorithm = active_kernel(store, "memory.importance");
    retrieve_ranked(store, scope, query, limit, &algorithm)
}

pub(crate) type SemanticScores = HashMap<String, (f64, &'static str)>;
pub(crate) fn semantic_cache() -> &'static Mutex<HashMap<String, SemanticScores>> {
    static CACHE: OnceLock<Mutex<HashMap<String, SemanticScores>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}
pub(crate) fn semantic_cache_key(store: &Store, scope: &MemoryScope, query: &str) -> String {
    use sha2::{Digest,Sha256};
    let mut sources=store.all("memory");sources.extend(store.all("memory_document_chunk"));
    // Canonical records include visibility, provenance and lifecycle, not only
    // text and second-resolution timestamps. Ignore recall counters: observing
    // a memory must not invalidate its embedding.
    let mut records=sources.into_iter().map(|mut record|{
        if let Some(fields)=record.as_object_mut(){
            fields.remove("uses");
            fields.remove("lastUsedAt");
            fields.remove("updatedAt");
        }
        record.to_string()
    }).collect::<Vec<_>>();
    records.sort_unstable();
    let mut digest=Sha256::new();
    for record in records {digest.update((record.len() as u64).to_le_bytes());digest.update(record.as_bytes());}
    let revision=format!("{:x}",digest.finalize());
    let configuration=json!([
        std::env::var("DOMINION_EMBEDDING_MODEL").ok(),
        std::env::var("DOMINION_RERANK_URL").ok()
    ]).to_string();
    stable_id(&[&store.cache_identity().to_string(), &scope.partition_key, &scope.session_id,
        scope.agent_id.as_deref().unwrap_or(""), query, &configuration, &revision])
}
pub(crate) fn cached_semantic_scores(store: &Store, scope: &MemoryScope, query: &str) -> Option<SemanticScores> {
    let key=semantic_cache_key(store, scope, query);
    semantic_cache().lock().ok()?.get(&key).cloned()
}
pub async fn prime_semantic_retrieval(store: &Store, scope: &MemoryScope, query: &str) {
    let key=semantic_cache_key(store, scope, query);
    if semantic_cache().lock().ok().is_some_and(|cache| cache.contains_key(&key)) { return; }
    let mut candidates=store.memory_retrieval_candidates(&scope.partition_key, &scope.session_id, scope.agent_id.as_deref());
    candidates.extend(store.all("memory_document_chunk").into_iter().map(|mut r|{r["recordKind"]=json!("memory_document_chunk");r}));
    let mut visibility=RecallCache::default();
    let records = candidates.into_iter()
        .filter(|record| recallable_cached(store, record, scope, &mut visibility)).collect::<Vec<_>>();
    if records.is_empty() { return; }
    let documents = records.iter().map(|record| record["text"].as_str().unwrap_or("").to_string()).collect::<Vec<_>>();
    let (scores, method) = crate::conversation::chat::hybrid_retrieval::scores(query, &documents).await;
    let semantic = records.iter().zip(scores).filter_map(|(record, score)|
        record["id"].as_str().map(|id| (id.to_string(), (score, method))))
        .collect::<HashMap<_, _>>();
    // The database can change while waiting for the embedding server.
    // Never publish old scores under a new corpus revision, and do not cache
    // a temporary offline fallback as though dense retrieval were available.
    if method=="lexical-fallback" || semantic_cache_key(store, scope, query)!=key { return; }
    if let Ok(mut cache) = semantic_cache().lock() {
        if cache.len() >= 4096 { cache.clear(); }
        cache.insert(key, semantic);
    }
}
pub async fn retrieve_semantic(store: &Store, scope: &MemoryScope, query: &str, limit: usize) -> Vec<Value> {
    prime_semantic_retrieval(store, scope, query).await;
    retrieve(store, scope, query, limit)
}

/// Uses the exact kernel selected by the agent's UCB at the start of this turn.
/// The compatibility wrapper above retains explicit global activation.
pub(crate) fn retrieve_ranked(
    store: &Store, scope: &MemoryScope, query: &str, limit: usize, algorithm: &Value,
) -> Vec<Value> {
    let rerank = active_kernel(store, "memory.rerank");
    retrieve_ranked_with_rerank(store, scope, query, limit, algorithm, &rerank)
}

pub(crate) fn historical_memory_query(query: &str) -> bool {
    let query = query.to_lowercase();
    ["이전", "예전", "과거", "전에", "당시", "원래", "바꾸기 전", "수정 전",
     "before", "previous", "used to", "formerly", "historical", "last version"]
        .iter().any(|marker| query.contains(marker))
}

pub(crate) fn historical_query_terms(query: &str) -> BTreeSet<String> {
    let mut query = query.to_lowercase();
    for marker in ["바꾸기 전", "수정 전", "used to", "last version", "이전", "예전",
        "과거", "전에", "당시", "원래", "before", "previous", "formerly", "historical"] {
        query = query.replace(marker, " ");
    }
    terms(&query)
}

pub(crate) fn retrieve_ranked_with_rerank(
    store: &Store, scope: &MemoryScope, query: &str, limit: usize,
    algorithm: &Value, rerank: &Value,
) -> Vec<Value> {
    let semantic = cached_semantic_scores(store, scope, query);
    retrieve_ranked_with_score_map(store,scope,query,limit,algorithm,rerank,semantic.as_ref())
}

pub(crate) fn retrieve_ranked_with_score_map(store:&Store,scope:&MemoryScope,query:&str,limit:usize,
    algorithm:&Value,rerank:&Value,semantic:Option<&HashMap<String,(f64,&'static str)>>)->Vec<Value>{
    let query_terms = terms(query);
    let compact_query = normalize(query);
    let mut cache = RecallCache::default();
    let mut all_records = store.memory_retrieval_candidates(
        &scope.partition_key, &scope.session_id, scope.agent_id.as_deref(),
    );
    all_records.extend(store.all("memory_document_chunk").into_iter().map(|mut r|{r["recordKind"]=json!("memory_document_chunk");r}));
    let mut records = all_records.iter()
        .filter(|record| recallable_cached(store, record, scope, &mut cache))
        .cloned()
        .collect::<Vec<_>>();
    // Compression archives evidence without deleting it. A summary may omit
    // the one term the owner later asks for; reopen only archived originals
    // whose own evidence matches BETTER than the currently visible summary.
    // The active summary must authorize access, and every original must pass
    // the same visibility/provenance checks after a temporary lifecycle override.
    let summaries = records.iter()
        .filter(|record| record["source"] == "compression"
            && record["status"] == "active")
        .filter_map(|record| record["id"].as_str().map(|id| (id.to_string(), record.clone())))
        .collect::<HashMap<_, _>>();
    let mut restored = 0usize;
    for original in &all_records {
        if restored >= MAX_RETRIEVAL_CANDIDATES || query_terms.is_empty()
            || original["status"] != "archived"
            || original["archiveReason"] != "extractive compression; original evidence preserved"
        { continue; }
        let Some(parent_id) = original["compressedInto"].as_str() else { continue; };
        let Some(summary) = summaries.get(parent_id) else { continue; };
        if !summary["compressedFrom"].as_array()
            .is_some_and(|ids| ids.contains(&original["id"]))
        { continue; }
        if !["scope", "partitionKey", "agentId", "sessionId", "sourceAuthorKey", "type"]
            .iter().all(|key| original[*key] == summary[*key])
        { continue; }
        let original_text = original["text"].as_str().unwrap_or("");
        let original_terms = terms(original_text);
        let summary_terms = terms(summary["text"].as_str().unwrap_or(""));
        if query_terms.intersection(&original_terms).count()
            <= query_terms.intersection(&summary_terms).count()
        { continue; }
        let mut eligibility_check = original.clone();
        eligibility_check["status"] = json!("active");
        if !recallable_cached(store, &eligibility_check, scope, &mut cache) {
            continue;
        }
        // Return the original archived identity and evidence, not a fabricated
        // new memory or a durable status change. The selection manifest can
        // now attribute this recall to the actual source.
        let mut recovered = original.clone();
        recovered["retrievalSource"] = json!("compressed_archive");
        records.push(recovered);
        restored += 1;
    }
    // Keep superseded versions out of normal recall. For an explicit history
    // question, follow their revision chain and reopen only same-scope evidence
    // that matches better than its current successor. Stored status is untouched.
    if historical_memory_query(query) {
        let historical_terms = historical_query_terms(query);
        if !historical_terms.is_empty() {
            let by_id = all_records.iter().filter_map(|record| record["id"].as_str()
                .map(|id| (id, record))).collect::<HashMap<_, _>>();
            let mut reopened = 0usize;
            for previous in &all_records {
                if reopened >= MAX_RETRIEVAL_CANDIDATES
                    || previous["status"] != "superseded" || previous["key"].is_null()
                { continue; }
                let old_terms = terms(previous["text"].as_str().unwrap_or(""));
                let old_overlap = historical_terms.intersection(&old_terms).count();
                if old_overlap == 0 { continue; }
                let mut successor_id = previous["supersededBy"].as_str();
                let mut current = None;
                for _ in 0..32 {
                    let Some(id) = successor_id else { break };
                    let Some(candidate) = by_id.get(id).copied() else { break };
                    if candidate["status"] == "active" { current = Some(candidate); break; }
                    if candidate["status"] != "superseded" { break; }
                    successor_id = candidate["supersededBy"].as_str();
                }
                let Some(current) = current else { continue };
                if !["key", "scope", "partitionKey", "agentId", "sessionId", "sourceAuthorKey", "type"]
                    .iter().all(|field| previous[*field] == current[*field])
                { continue; }
                let current_terms = terms(current["text"].as_str().unwrap_or(""));
                if old_overlap <= historical_terms.intersection(&current_terms).count() { continue; }
                let mut eligibility_check = previous.clone();
                eligibility_check["status"] = json!("active");
                if !recallable_cached(store, &eligibility_check, scope, &mut cache) { continue; }
                let mut historical = previous.clone();
                historical["retrievalSource"] = json!("historical_revision");
                records.push(historical);
                reopened += 1;
            }
        }
    }
    if let Some(semantic)=semantic { for record in &mut records { if let Some(id)=record["id"].as_str() { if let Some((score,method))=semantic.get(id) { record["_semanticScore"]=json!(score);record["_semanticMethod"]=json!(method); } } } }
    records.sort_by(|a, b| {
        b.get("learnedAt")
            .unwrap_or(&b["createdAt"])
            .as_str()
            .unwrap_or("")
            .cmp(
                a.get("learnedAt")
                    .unwrap_or(&a["createdAt"])
                    .as_str()
                    .unwrap_or(""),
            )
            .then_with(|| b["id"].as_str().cmp(&a["id"].as_str()))
    });
    // One current record per scoped fact key. Filter *before* calculating
    // corpus statistics so archived and private memories cannot affect IDF.
    let mut fact_keys = HashSet::new();
    records.retain(|record| {
        if record["retrievalSource"] == "historical_revision" { return true; }
        let Some(key) = record["key"].as_str() else { return true };
        let owner = format!("{}:{}:{}:{}",
            record["partitionKey"].as_str().unwrap_or("local"),
            record["agentId"].as_str().unwrap_or("default"),
            record["sourceAuthorKey"].as_str().unwrap_or("owner"), key);
        fact_keys.insert(owner)
    });
    let rerank_strategy = rerank["implementation"].as_str()
        .or_else(||rerank["variant"].as_str())
        .unwrap_or("evidence-lineage-2026");
    let mut scored = records.into_iter().filter_map(|mut record| {
        let text=record["text"].as_str()?;
        let memory_terms=terms(text);
        let matched=query_terms.intersection(&memory_terms).count();
        let phrase=compact_query.chars().count()>=2 && normalize(text).contains(&compact_query);
        let importance=record["importance"].as_f64().unwrap_or(0.5).clamp(0.0,1.0);
        let always=importance>=0.7 && matches!(record["type"].as_str(),Some("preference"|"procedure"));
        let semantic_score=record["_semanticScore"].as_f64();
        if matched==0 && !phrase && !always && semantic_score.unwrap_or(0.0)<0.45 { return None; }
        let lexical_relevance=matched as f64/(query_terms.len() as f64*memory_terms.len().max(1) as f64).sqrt();
        let relevance=semantic_score.unwrap_or(lexical_relevance);
        let importance_strategy=algorithm["implementation"].as_str()
            .or_else(||algorithm["variant"].as_str()).unwrap_or("recency-uses");
        let bonus=importance_bonus(&record,importance_strategy,algorithm);
        let provenance_tier = if rerank_strategy=="evidence-lineage-2026" {
            native_lineage_tier(store, &mut cache, &record)
        } else {0};
        record["retrievalEvidence"] = json!({
            "basis": "persisted_native_message_lineage",
            "tier": provenance_tier,
            "unverified": provenance_tier == 0,
            "relevanceMethod":record["_semanticMethod"].as_str().unwrap_or("lexical-fallback"),
            "relevance":relevance,
            "counterexamples": record["counterexampleIds"].as_array().map(Vec::len).unwrap_or(0)
        });
        record.as_object_mut().map(|object|{object.remove("_semanticScore");object.remove("_semanticMethod");});
        let provenance_bonus = if rerank_strategy=="evidence-lineage-2026" {importance * 0.15} else {0.0};
        let score=if always {2.0+importance+bonus+provenance_bonus}
            else {relevance*10.0+if phrase {4.0}else{0.0}+importance+bonus+provenance_bonus};
        Some((always,score,provenance_tier,record))
    }).collect::<Vec<_>>();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.2.cmp(&a.2))
            .then_with(||b.1.total_cmp(&a.1))
            .then_with(|| {
                b.3["createdAt"].as_str().unwrap_or("")
                    .cmp(a.3["createdAt"].as_str().unwrap_or(""))
            })
            .then_with(||a.3["id"].as_str().cmp(&b.3["id"].as_str()))
    });
    let mut seen = HashSet::new();
    scored
        .into_iter()
        .filter_map(|(_, _, _, record)| {
            let key = format!(
                "{}:{}",
                record["sourceAuthorKey"].as_str().unwrap_or("owner"),
                normalize(record["text"].as_str().unwrap_or(""))
            );
            seen.insert(key).then_some(record)
        })
        // Room context requests a wider candidate pool (128) and applies its
        // own token budget afterwards. The old hard cap of 20 silently dropped
        // most of that pool before the budget could judge it.
        .take(limit.min(MAX_RETRIEVAL_CANDIDATES))
        .collect()
}
