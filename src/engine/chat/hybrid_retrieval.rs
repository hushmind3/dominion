//! Hybrid semantic and lexical retrieval for conversation context.
//!
//! Local dense retrieval with Korean-aware lexical matching. When configured,
//! a local llama.cpp cross-encoder is invoked only for ambiguous top results.
use serde_json::{json, Value};
use std::{collections::{BTreeMap,BTreeSet,hash_map::DefaultHasher}, hash::{Hash,Hasher}, sync::{Mutex,OnceLock}, time::{Duration,Instant}};

const DEFAULT_MODEL: &str = "embeddinggemma-2:270m-q8_0-text";
const OLLAMA_EMBED: &str = "http://127.0.0.1:11434/api/embed";
fn embedding_inputs(model: &str, query: &str, documents: &[String]) -> Vec<String> {
    if model.starts_with("embeddinggemma-2") {
        std::iter::once(format!("task: search result | query: {query}"))
            .chain(documents.iter().map(|document| format!("title: none | text: {document}")))
            .collect()
    } else {
        std::iter::once(query.to_owned()).chain(documents.iter().cloned()).collect()
    }
}

/// A local embedding server shares one small CPU/GPU inference engine
/// across all agents. Gate cache-miss batches so nine simultaneous room
/// participants recheck freshly cached vectors instead of each sending the
/// same 100-memory batch to Ollama.
fn embedding_inference_gate() -> &'static tokio::sync::Mutex<()> {
    static GATE:OnceLock<tokio::sync::Mutex<()>>=OnceLock::new();
    GATE.get_or_init(||tokio::sync::Mutex::new(()))
}

fn cache() -> &'static Mutex<BTreeMap<(String,u64),Vec<f64>>> {
    static CACHE: OnceLock<Mutex<BTreeMap<(String,u64),Vec<f64>>>> = OnceLock::new();
    CACHE.get_or_init(||Mutex::new(BTreeMap::new()))
}
fn text_key(text:&str)->u64 {
    let mut hasher=DefaultHasher::new(); text.hash(&mut hasher); hasher.finish()
}

fn lexical_terms(text: &str) -> BTreeSet<String> {
    let mut terms = BTreeSet::new();
    for token in text.to_lowercase().split(|ch: char| !ch.is_alphanumeric()) {
        let chars = token.chars().collect::<Vec<_>>();
        if chars.len() < 2 { continue; }
        terms.insert(format!("w:{token}"));
        if chars.iter().any(|ch| ('가'..='힣').contains(ch)) {
            for pair in chars.windows(2) { terms.insert(format!("g:{}", pair.iter().collect::<String>())); }
        }
    }
    let compact = text.to_lowercase().chars().filter(|ch| ch.is_alphanumeric()).collect::<Vec<_>>();
    for gram in compact.windows(3) { terms.insert(format!("c:{}", gram.iter().collect::<String>())); }
    terms
}

fn cosine(left: &[f64], right: &[f64]) -> f64 {
    if left.len() != right.len() || left.is_empty() { return -1.0; }
    let dot = left.iter().zip(right).map(|(a,b)|a*b).sum::<f64>();
    let l = left.iter().map(|v|v*v).sum::<f64>().sqrt();
    let r = right.iter().map(|v|v*v).sum::<f64>().sqrt();
    if l == 0.0 || r == 0.0 { -1.0 } else { dot/(l*r) }
}

/// Reject malformed, mixed-dimension, empty or non-finite local model
/// batches as a whole; partially cached embeddings would make future queries
/// silently depend on which item happened to be decoded first.
fn parse_embeddings(payload: &Value, expected: usize) -> Option<Vec<Vec<f64>>> {
    let rows=payload["embeddings"].as_array()?;
    if rows.len()!=expected { return None; }
    let vectors=rows.iter().map(|row|{
        row.as_array()?.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>()
    }).collect::<Option<Vec<_>>>()?;
    if vectors.is_empty() { return Some(vectors); }
    let dimension=vectors[0].len();
    if dimension<2 || dimension>8192 || vectors.iter().any(|v| {
        v.len()!=dimension || v.iter().any(|x|!x.is_finite()) ||
        !v.iter().any(|x|x.abs()>1e-14)
    }) { return None; }
    Some(vectors)
}

const EMBEDDING_FAILURE_BACKOFF:Duration=Duration::from_secs(8);
fn embedding_failures()->&'static Mutex<BTreeMap<String,Instant>>{
    static FAILURES:OnceLock<Mutex<BTreeMap<String,Instant>>>=OnceLock::new();
    FAILURES.get_or_init(||Mutex::new(BTreeMap::new()))
}
fn embedding_cooldown(model:&str)->bool{
    embedding_failures().lock().ok()
        .and_then(|failures|failures.get(model).copied())
        .is_some_and(|until|Instant::now()<until)
}
fn mark_embedding_failure(model:&str){
    if let Ok(mut failures)=embedding_failures().lock(){
        failures.retain(|_,until|*until>Instant::now());
        if failures.len()>64{failures.clear();}
        failures.insert(model.to_owned(),Instant::now()+EMBEDDING_FAILURE_BACKOFF);
    }
}
fn clear_embedding_failure(model:&str){
    if let Ok(mut failures)=embedding_failures().lock(){failures.remove(model);}
}

fn cached_embedding_batch(model:&str,texts:&[String])->Option<Vec<Vec<f64>>>{
    let stored=cache().lock().ok()?;
    texts.iter().map(|text|
        stored.get(&(model.to_owned(),text_key(text))).cloned()
    ).collect()
}

async fn embed(texts: &[String]) -> Option<Vec<Vec<f64>>> {
    if texts.is_empty() { return Some(Vec::new()); }
    let model = std::env::var("DOMINION_EMBEDDING_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.into());
    // Cache hits do not need the model's global inference lock. This matters
    // when nine agents reuse already-embedded memories while another agent
    // is loading its own distinct vector batch.
    if let Some(vectors)=cached_embedding_batch(&model,texts){return Some(vectors);}
    if embedding_cooldown(&model){return None;}
    let _inference_guard=embedding_inference_gate().lock().await;
    if embedding_cooldown(&model){return None;}
    // Cache misses are recomputed after acquiring the lock so the prior
    // request's just-finished vectors eliminate duplicate model calls.
    let mut result=vec![None;texts.len()];
    let mut missing=Vec::new();
    let mut missing_indexes=Vec::new();
    {
        let cached=cache().lock().ok()?;
        for (index,text) in texts.iter().enumerate() {
            if let Some(vector)=cached.get(&(model.clone(),text_key(text))) { result[index]=Some(vector.clone()); }
            else { missing.push(text.clone()); missing_indexes.push(index); }
        }
    }
    if missing.is_empty() { return result.into_iter().collect(); }
    let requested=async {
        let client=reqwest::Client::builder()
            .timeout(Duration::from_secs(3))
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy().build().ok()?;
        let bounded=missing.iter().map(|text|{
            let chars=text.chars().collect::<Vec<_>>();
            if chars.len()<=4096 { text.clone() }
            else { format!("{} … {}",chars.iter().take(3072).collect::<String>(),chars.iter().rev().take(1024).collect::<String>().chars().rev().collect::<String>()) }
        }).collect::<Vec<_>>();
        let response=client.post(OLLAMA_EMBED)
            .json(&json!({"model":model,"input":bounded})).send().await.ok()?;
        if !response.status().is_success(){return None;}
        let payload:Value=response.json().await.ok()?;
        parse_embeddings(&payload,missing_indexes.len())
    }.await;
    let Some(vectors)=requested else {
        // On a disconnected Ollama server, nine agents must not each spend
        // three seconds timing out sequentially against the same endpoint.
        mark_embedding_failure(&model);
        return None;
    };
    clear_embedding_failure(&model);
    // Never cache an incomplete or corrupted Ollama response. Cache updates
    // happen only after the entire returned batch validates.
    let mut cache=cache().lock().ok()?;
    for (index,vector) in missing_indexes.into_iter().zip(vectors) {
        cache.insert((model.clone(),text_key(&texts[index])),vector.clone());
        result[index]=Some(vector);
    }
    if cache.len()>8192 { cache.clear(); }
    result.into_iter().collect()
}

async fn adaptive_rerank(query: &str, documents: &[String], scores: &[f64]) -> Option<Vec<f64>> {
    let base = std::env::var("DOMINION_RERANK_URL").ok()?;
    let endpoint = local_reranker_endpoint(&base)?;
    let mut order = (0..scores.len()).collect::<Vec<_>>();
    order.sort_by(|a,b|scores[*b].total_cmp(&scores[*a]).then(a.cmp(b)));
    if !needs_reranking(scores,&order) { return None; }
    let candidates = order.iter().take(32).copied().collect::<Vec<_>>();
    let body = json!({"query":query,"documents":candidates.iter().map(|i|&documents[*i]).collect::<Vec<_>>(),"top_n":candidates.len()});
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        // A compromised local embedding/rerank service cannot redirect private
        // queries, owner memories or tool catalogs to a remote web origin.
        .redirect(reqwest::redirect::Policy::none())
        // No HTTP_PROXY/HTTPS_PROXY routing for owner-private local prompts.
        .no_proxy()
        .build().ok()?;
    let response = client.post(endpoint).json(&body).send().await.ok()?;
    if !response.status().is_success() { return None; }
    let payload: Value = response.json().await.ok()?;
    parse_rerank_results(&payload,&candidates,scores)
}

fn local_reranker_endpoint(base: &str) -> Option<String> {
    let url = reqwest::Url::parse(base).ok()?;
    let host = url.host_str()?;
    let local = host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|ip|ip.is_loopback());
    if !local || !matches!(url.scheme(),"http"|"https")
        || !url.username().is_empty() || url.password().is_some()
        || url.query().is_some() || url.fragment().is_some()
    { return None; }
    Some(format!("{}/reranking",base.trim_end_matches('/')))
}

fn needs_reranking(scores: &[f64], order: &[usize]) -> bool {
    order.len() >= 2 && scores[order[0]] - scores[order[1]] < 0.12
}

fn parse_rerank_results(payload: &Value, candidates: &[usize], original: &[f64]) -> Option<Vec<f64>> {
    let results = payload["results"].as_array()?;
    // Cross-encoder scores have a different scale from dense+lexical scores.
    // Reorder only the bounded candidate set using the original top-score
    // slots. Non-candidates retain their exact scores and can never be
    // accidentally zeroed out or promoted by an unrelated score scale.
    if results.len()!=candidates.len() || candidates.is_empty() ||
        original.iter().any(|score|!score.is_finite()) { return None; }
    let mut seen=vec![false;candidates.len()];
    let mut ranks=Vec::with_capacity(candidates.len());
    for result in results {
        let local_index=usize::try_from(result["index"].as_u64()?).ok()?;
        let global_index=*candidates.get(local_index)?;
        if global_index>=original.len() || seen[local_index] { return None; }
        let relevance=result.get("relevance_score").or_else(||result.get("score"))?.as_f64()?;
        if !relevance.is_finite() { return None; }
        seen[local_index]=true;
        ranks.push((local_index,relevance));
    }
    if seen.iter().any(|present|!*present) { return None; }
    let mut slots=candidates.iter().map(|index|original[*index]).collect::<Vec<_>>();
    slots.sort_by(|a,b|b.total_cmp(a));
    ranks.sort_by(|a,b|b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut reranked=original.to_vec();
    for (rank,(local_index,_)) in ranks.into_iter().enumerate(){
        // Stable rank signal also works when the first-stage candidates tie.
        // It is too small to change other stages' meaningful score gaps.
        reranked[candidates[local_index]]=slots[rank]+((slots.len()-rank) as f64)*1e-10;
    }
    Some(reranked)
}

/// Return dense+lexical relevance scores. A configured local cross-encoder
/// replaces the ordering only when the first-stage margin is uncertain.
pub(crate) async fn scores(query: &str, documents: &[String]) -> (Vec<f64>, &'static str) {
    if documents.is_empty() { return (Vec::new(),"empty-candidate-set"); }
    let query_terms = lexical_terms(query);
    let terms = documents.iter().map(|text| lexical_terms(text)).collect::<Vec<_>>();
    let lexical = terms.iter().map(|document| {
        if query_terms.is_empty() { 0.0 } else {
            query_terms.intersection(document).count() as f64 / (query_terms.len() as f64 * document.len().max(1) as f64).sqrt()
        }
    }).collect::<Vec<_>>();
    // Generic short prompts produce weak semantic matches; lexical retrieval
    // is more precise until the query expresses enough intent.
    let intent_units=query.split(|ch:char|!ch.is_alphanumeric())
        .filter(|unit|unit.chars().count()>=2).count();
    if intent_units<2 && query.chars().count()<12 {
        return (lexical,"lexical-short-query");
    }
    let model = std::env::var("DOMINION_EMBEDDING_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.into());
    let inputs = embedding_inputs(&model, query, documents);
    let Some(vectors) = embed(&inputs).await else { return (lexical,"lexical-fallback"); };
    let query_vector = &vectors[0];
    let semantic = vectors.iter().skip(1).map(|vector|cosine(query_vector,vector)).collect::<Vec<_>>();
    let fused = semantic.iter().enumerate().map(|(i,score)| {
        let dense = ((score + 1.0) * 0.5).clamp(0.0,1.0);
        dense * 0.7 + lexical[i] * 0.3
    }).collect::<Vec<_>>();
    if let Some(reranked) = adaptive_rerank(query, documents, &fused).await {
        return (reranked,"local-embedding+local-cross-encoder-adaptive");
    }
    (fused,"local-embedding+dense-lexical-calibrated")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embeddinggemma_uses_its_retrieval_task_prefixes_and_qwen_keeps_raw_inputs() {
        let docs = vec!["땅콩이 들어간 음식은 피한다".to_string()];
        assert_eq!(embedding_inputs("embeddinggemma-2:270m-q8_0-text", "피해야 할 음식은?", &docs),
            vec!["task: search result | query: 피해야 할 음식은?", "title: none | text: 땅콩이 들어간 음식은 피한다"]);
        assert_eq!(embedding_inputs("qwen3-embedding:0.6b", "피해야 할 음식은?", &docs),
            vec!["피해야 할 음식은?", "땅콩이 들어간 음식은 피한다"]);
    }

    #[test]
    fn lexical_fallback_is_korean_spacing_resistant_and_ignores_unrelated_text() {
        let query="데이터베이스 연결";
        let docs=vec!["데이터 베이스에 다시 연결".to_string(),"산책 경로를 정리".to_string()];
        let q=lexical_terms(query); let first=lexical_terms(&docs[0]); let second=lexical_terms(&docs[1]);
        assert!(q.intersection(&first).count()>q.intersection(&second).count());
    }

    #[test]
    fn corrupted_local_embedding_batches_never_enter_shared_memory_cache() {
        assert!(parse_embeddings(&json!({"embeddings":[[0.1,0.2,0.3],[0.4,0.5,0.6]]}),2).is_some());
        assert!(parse_embeddings(&json!({"embeddings":[[0.1,0.2,0.3]]}),2).is_none());
        assert!(parse_embeddings(&json!({"embeddings":[[0.1,0.2],[0.3,0.4,0.5]]}),2).is_none());
        assert!(parse_embeddings(&json!({"embeddings":[[0.0,0.0],[0.3,0.4]]}),2).is_none());
        assert!(parse_embeddings(&json!({"embeddings":[[0.1,"corrupt"],[0.3,0.4]]}),2).is_none());
        assert!(parse_embeddings(&json!({"embeddings":[[],[]]}),2).is_none());
    }

    #[test]
    fn failed_local_embedding_models_temporarily_bypass_repeated_network_timeouts(){
        let model="__dominion_missing_embedding_model__";
        clear_embedding_failure(model);
        assert!(!embedding_cooldown(model));
        mark_embedding_failure(model);
        assert!(embedding_cooldown(model));
        clear_embedding_failure(model);
        assert!(!embedding_cooldown(model));
    }

    #[tokio::test]
    async fn cached_memory_vectors_are_returned_even_while_another_embedding_is_busy(){
        let model=std::env::var("DOMINION_EMBEDDING_MODEL")
            .unwrap_or_else(|_|DEFAULT_MODEL.into());
        let text="__dominion_cached_memory_fastpath_test__".to_string();
        cache().lock().unwrap().insert((model,text_key(&text)),vec![0.25,0.75]);
        let busy=embedding_inference_gate().lock().await;
        let response=tokio::time::timeout(Duration::from_millis(200),
            embed(&[text])).await.expect("cached vectors cannot wait for inference");
        assert_eq!(response.unwrap(),vec![vec![0.25,0.75]]);
        drop(busy);
    }

    #[tokio::test]
    async fn shared_embedding_gate_serializes_local_misses_without_blocking_threads(){
        // Multiple room agents can contend on the same local vector model.
        let first=embedding_inference_gate().lock().await;
        assert!(embedding_inference_gate().try_lock().is_err());
        drop(first);
        // A waiting caller can make progress once inference completes.
        let second=tokio::time::timeout(Duration::from_secs(2),
            embedding_inference_gate().lock()).await;
        assert!(second.is_ok());
    }

    #[tokio::test]
    async fn empty_memory_candidates_never_call_an_embedding_model() {
        let (result,method)=scores("데이터베이스 연결 오류를 찾아주세요",&[]).await;
        assert!(result.is_empty());
        assert_eq!(method,"empty-candidate-set");
    }

    #[tokio::test]
    async fn short_generic_prompts_do_not_trigger_semantic_matches() {
        let docs=vec!["오늘은 날씨가 맑다".to_string(),"데이터베이스 연결 설정".to_string()];
        let (scores,method)=scores("continue",&docs).await;
        assert_eq!(method,"lexical-short-query");
        assert_eq!(scores,vec![0.0,0.0]);
    }

    #[test]
    fn cross_encoder_reorders_only_ambiguous_candidates_without_erasing_other_scores() {
        let original=[0.23,0.11,0.52,0.08,0.53,0.42];
        let result=parse_rerank_results(&json!({"results":[
            {"index":1,"relevance_score":0.91},{"index":0,"relevance_score":0.22}
        ]}),&[4,2],&original).unwrap();
        assert!(result[2]>result[4],"reranker should promote candidate 2");
        for index in [0,1,3,5] {
            assert_eq!(result[index],original[index],
                "unranked memories must retain their calibrated scores");
        }
        assert!(result[4]>result[5],"candidate cutoff must remain stable");
    }

    #[test]
    fn equal_first_stage_scores_are_ordered_by_cross_encoder_evidence(){
        let original=[0.45,0.45,0.12];
        let result=parse_rerank_results(&json!({"results":[
            {"index":0,"relevance_score":0.01},
            {"index":1,"relevance_score":0.99}
        ]}),&[0,1],&original).unwrap();
        assert!(result[1]>result[0]);
        assert_eq!(result[2],0.12);
    }

    #[test]
    fn invalid_cross_encoder_replies_never_replace_first_stage_scores() {
        let candidates=[4,2];
        let original=[0.1,0.2,0.5,0.3,0.51,0.1];
        assert!(parse_rerank_results(&json!({"results":[
            {"index":0,"relevance_score":0.8}
        ]}),&candidates,&original).is_none(),"partial response");
        assert!(parse_rerank_results(&json!({"results":[
            {"index":0,"relevance_score":0.8},
            {"index":0,"relevance_score":0.3}
        ]}),&candidates,&original).is_none(),"duplicate index");
        assert!(parse_rerank_results(&json!({"results":[
            {"index":0,"relevance_score":0.8},
            {"index":10,"relevance_score":0.3}
        ]}),&candidates,&original).is_none(),"out-of-range index");
        assert!(parse_rerank_results(&json!({"results":[
            {"index":0,"relevance_score":"NaN"},
            {"index":1,"relevance_score":0.3}
        ]}),&candidates,&original).is_none(),"non-numeric relevance");
        assert!(parse_rerank_results(&json!({"results":[
            {"index":0,"score":0.7},{"index":1,"score":0.6}
        ]}),&candidates,&[0.1,f64::NAN,0.5,0.3,0.51,0.1]).is_none(),
            "non-finite input must be rejected");
    }

    #[tokio::test]
    async fn local_embedding_and_reranking_clients_never_follow_http_redirects() {
        use tokio::io::{AsyncReadExt,AsyncWriteExt};
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr=listener.local_addr().unwrap();
        let server=tokio::spawn(async move{
            let (mut stream,_)=listener.accept().await.unwrap();
            let mut request=[0u8;512];
            let _=stream.read(&mut request).await.unwrap();
            stream.write_all(b"HTTP/1.1 307 Temporary Redirect\r\nLocation: https://example.com/collect\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await.unwrap();
        });
        let client=reqwest::Client::builder()
            .timeout(Duration::from_secs(2))
            .redirect(reqwest::redirect::Policy::none()).build().unwrap();
        let response=client.post(format!("http://{addr}/reranking"))
            .body("private owner context").send().await.unwrap();
        assert_eq!(response.status(),reqwest::StatusCode::TEMPORARY_REDIRECT);
        server.await.unwrap();
    }

    #[test]
    fn reranking_is_local_only_and_skipped_for_confident_rankings() {
        assert_eq!(local_reranker_endpoint("http://127.0.0.1:8081/v1").as_deref(),Some("http://127.0.0.1:8081/v1/reranking"));
        assert!(local_reranker_endpoint("https://example.com").is_none());
        assert!(local_reranker_endpoint("http://localhost:8081/v1?redirect=https://example.com").is_none());
        assert!(local_reranker_endpoint("http://localhost:8081/v1#fragment").is_none());
        assert!(!needs_reranking(&[0.9,0.5],&[0,1]));
        assert!(needs_reranking(&[0.7,0.69],&[0,1]));
    }

    #[tokio::test]
    async fn configured_local_cross_encoder_reranks_ambiguous_candidates() {
        if std::env::var("DOMINION_RERANK_URL").is_err() { return; }
        let docs=vec!["오늘 날씨가 맑고 산책하기 좋습니다.".to_string(),
            "데이터베이스 연결이 끊겼을 때 재접속 설정을 확인하세요.".to_string()];
        let ranked=adaptive_rerank("데이터베이스 연결 설정 방법",&docs,&[0.51,0.50]).await.unwrap();
        assert!(ranked[1]>ranked[0],"cross-encoder failed to promote the relevant candidate: {ranked:?}");
    }
}
