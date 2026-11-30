//! Hybrid semantic and lexical retrieval for conversation context.
//!
//! Local dense retrieval with Korean-aware lexical matching. When configured,
//! a local llama.cpp cross-encoder is invoked only for ambiguous top results.
use serde_json::{json, Value};
use std::{collections::{BTreeMap,BTreeSet}, sync::{Mutex,OnceLock}, time::Duration};
use sha2::{Digest,Sha256};
const EMBED_BATCH:usize=32;
const MAX_VECTOR_DIM:usize=4096;
const MAX_EMBED_CACHE_ENTRIES:usize=1024;
const MAX_MODEL_RESPONSE_BYTES:usize=4*1024*1024;
const EMBED_DEADLINE:Duration=Duration::from_secs(5);

const DEFAULT_MODEL: &str = "embeddinggemma-2:270m-q8_0-text";
const OLLAMA_EMBED: &str = "http://127.0.0.1:11434/api/embed";

/// Private owner context must not be forwarded through an ambient HTTP proxy
/// or a redirect from the supposedly local model server.
fn local_client() -> Option<reqwest::Client> {
    reqwest::Client::builder().no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(3)).build().ok()
}
fn embedding_inputs(model: &str, query: &str, documents: &[String]) -> Vec<String> {
    if model.starts_with("embeddinggemma-2") {
        std::iter::once(format!("task: search result | query: {query}"))
            .chain(documents.iter().map(|document| format!("title: none | text: {document}")))
            .collect()
    } else {
        std::iter::once(query.to_owned()).chain(documents.iter().cloned()).collect()
    }
}

type EmbedKey=(String,[u8;32]);
fn cache() -> &'static Mutex<BTreeMap<EmbedKey,Vec<f64>>> {
    static CACHE: OnceLock<Mutex<BTreeMap<EmbedKey,Vec<f64>>>> = OnceLock::new();
    CACHE.get_or_init(||Mutex::new(BTreeMap::new()))
}
fn text_key(text:&str)->[u8;32] {
    Sha256::digest(text.as_bytes()).into()
}
fn bounded_text(text:&str)->String {
    if text.chars().take(4097).count()<=4096 {return text.to_owned();}
    let head=text.chars().take(3069).collect::<String>();
    let tail=text.chars().rev().take(1024).collect::<Vec<_>>().into_iter().rev().collect::<String>();
    format!("{head} … {tail}")
}
/// Cap the decoded HTTP body even if a local provider ignores Content-Length.
async fn bounded_json(mut response:reqwest::Response)->Option<Value>{
    if !response.status().is_success()
        || response.content_length().is_some_and(|n|n>MAX_MODEL_RESPONSE_BYTES as u64){return None;}
    let mut bytes=Vec::new();
    while let Some(chunk)=response.chunk().await.ok()?{
        if chunk.len()>MAX_MODEL_RESPONSE_BYTES.saturating_sub(bytes.len()){return None;}
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).ok()
}
/// Normalize once, with scale-first arithmetic to reject zero vectors and
/// prevent overflow/underflow from malformed or extreme provider outputs.
fn normalized_vector(value:&Value)->Option<Vec<f64>>{
    let values=value.as_array()?;
    if values.is_empty()||values.len()>MAX_VECTOR_DIM{return None;}
    let mut vector=values.iter().map(Value::as_f64).collect::<Option<Vec<_>>>()?;
    if vector.iter().any(|v|!v.is_finite()){return None;}
    let scale=vector.iter().map(|v|v.abs()).fold(0.0_f64,f64::max);
    if scale==0.0{return None;}
    for value in &mut vector{*value/=scale;}
    let norm=vector.iter().map(|v|v*v).sum::<f64>().sqrt();
    if !norm.is_finite()||norm==0.0{return None;}
    for value in &mut vector{*value/=norm;}
    Some(vector)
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
    left.iter().zip(right).map(|(a,b)|a*b).sum::<f64>().clamp(-1.0,1.0)
}

async fn embed(texts: &[String]) -> Option<Vec<Vec<f64>>> {
    if texts.is_empty(){return Some(Vec::new());}
    let model=std::env::var("DOMINION_EMBEDDING_MODEL").unwrap_or_else(|_|DEFAULT_MODEL.into());
    let bounded=texts.iter().map(|text|bounded_text(text)).collect::<Vec<_>>();
    let keys=bounded.iter().map(|text|(model.clone(),text_key(text))).collect::<Vec<_>>();
    let mut found=BTreeMap::new();
    let mut missing=BTreeMap::new();
    {
        let cached=cache().lock().ok()?;
        for (key,text) in keys.iter().zip(&bounded){
            if let Some(vector)=cached.get(key){found.insert(key.clone(),vector.clone());}
            else{missing.entry(key.clone()).or_insert(text);}
        }
    }
    // One bounded deadline covers the entire batch sequence, not each batch.
    // If any provider response is malformed, use lexical scores for the turn.
    if !missing.is_empty(){
        let client=local_client()?;
        let entries=missing.into_iter().collect::<Vec<_>>();
        let fresh=tokio::time::timeout(EMBED_DEADLINE,async{
            let mut fresh=BTreeMap::new();
            for group in entries.chunks(EMBED_BATCH){
                let input=group.iter().map(|(_,text)|*text).collect::<Vec<_>>();
                let response=client.post(OLLAMA_EMBED).json(&json!({"model":model,"input":input})).send().await.ok()?;
                let payload=bounded_json(response).await?;
                let vectors=payload["embeddings"].as_array()?;
                if vectors.len()!=group.len(){return None;}
                for ((key,_),value) in group.iter().zip(vectors){
                    fresh.insert(key.clone(),normalized_vector(value)?);
                }
            }
            Some(fresh)
        }).await.ok()??;
        found.extend(fresh.iter().map(|(key,value)|(key.clone(),value.clone())));
        let dimension=found.values().next()?.len();
        if found.values().any(|v|v.len()!=dimension){
            // A replaced model tag can change vector dimensions. Do not blend
            // incompatible old and new vectors, or poison subsequent turns.
            if let Ok(mut cached)=cache().lock(){cached.retain(|(name,_),_|name!=&model);}
            return None;
        }
        if let Ok(mut cached)=cache().lock(){
            for (key,vector) in fresh{
                if cached.len()>=MAX_EMBED_CACHE_ENTRIES {cached.clear();}
                cached.insert(key,vector);
            }
        }
    }
    let dimension=found.values().next()?.len();
    if found.values().any(|v|v.len()!=dimension){return None;}
    keys.iter().map(|key|found.get(key).cloned()).collect()
}

async fn adaptive_rerank(query: &str, documents: &[String], scores: &[f64]) -> Option<Vec<f64>> {
    let base = std::env::var("DOMINION_RERANK_URL").ok()?;
    let endpoint = local_reranker_endpoint(&base)?;
    let mut order = (0..scores.len()).collect::<Vec<_>>();
    order.sort_by(|a,b|scores[*b].total_cmp(&scores[*a]).then(a.cmp(b)));
    if !needs_reranking(scores,&order) { return None; }
    let candidates = order.iter().take(32).copied().collect::<Vec<_>>();
    let body = json!({"query":bounded_text(query),"documents":candidates.iter().map(|i|bounded_text(&documents[*i])).collect::<Vec<_>>(),"top_n":candidates.len()});
    let client = local_client()?;
    let response = client.post(endpoint).json(&body).send().await.ok()?;
    let payload=bounded_json(response).await?;
    parse_rerank_results(&payload,&candidates,scores.len())
}

fn local_reranker_endpoint(base: &str) -> Option<String> {
    let url = reqwest::Url::parse(base).ok()?;
    let host = url.host_str()?;
    let local = host == "localhost" || host.trim_matches(|c|c=='['||c==']')
        .parse::<std::net::IpAddr>().is_ok_and(|ip|ip.is_loopback());
    if !local || !matches!(url.scheme(),"http"|"https") || !url.username().is_empty()
        || url.password().is_some() || url.query().is_some() || url.fragment().is_some() { return None; }
    Some(format!("{}/reranking",base.trim_end_matches('/')))
}

fn needs_reranking(scores: &[f64], order: &[usize]) -> bool {
    order.len() >= 2 && scores[order[0]] - scores[order[1]] < 0.12
}

fn parse_rerank_results(payload: &Value, candidates: &[usize], total: usize) -> Option<Vec<f64>> {
    let results = payload["results"].as_array()?;
    if results.len()!=candidates.len() { return None; }
    let mut seen=BTreeSet::new();
    let mut reranked = vec![0.0; total];
    let mut raw_scores=Vec::new();
    for result in results {
        let local_index = result["index"].as_u64()? as usize;
        let global_index = *candidates.get(local_index)?;
        let relevance = result.get("relevance_score").or_else(||result.get("score"))?.as_f64()?;
        if !seen.insert(local_index) || global_index>=total || !relevance.is_finite() {return None;}
        raw_scores.push((global_index,relevance));
    }
    // Some rerankers emit logits rather than probabilities. Preserve ordering
    // without allowing unscored documents (zero) to outrank negative logits.
    let logits=raw_scores.iter().any(|(_,v)|!(0.0..=1.0).contains(v));
    for (index,value) in raw_scores{
        reranked[index]=if logits{(1.0/(1.0+(-value).exp())).max(f64::MIN_POSITIVE)}else{value};
    }
    (!results.is_empty()).then_some(reranked)
}

/// Return dense+lexical relevance scores. A configured local cross-encoder
/// replaces the ordering only when the first-stage margin is uncertain.
pub(crate) async fn scores(query: &str, documents: &[String]) -> (Vec<f64>, &'static str) {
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

/// Bounded pairwise semantic similarity for memory topic clustering. Embeddings
/// are requested in one local batch; the lexical path is retained only as an
/// offline fallback and uses the same normalized feature representation.
pub(crate) async fn pairwise_scores(documents: &[String]) -> (Vec<Vec<f64>>, &'static str) {
    let terms=documents.iter().map(|text|lexical_terms(text)).collect::<Vec<_>>();
    let lexical=|left:usize,right:usize|{
        let a=&terms[left];let b=&terms[right];
        if a.is_empty()||b.is_empty(){0.0}else{
            a.intersection(b).count() as f64/(a.len() as f64*b.len() as f64).sqrt()
        }
    };
    let model=std::env::var("DOMINION_EMBEDDING_MODEL").unwrap_or_else(|_|DEFAULT_MODEL.into());
    let inputs=if model.starts_with("embeddinggemma-2"){
        documents.iter().map(|document|format!("title: none | text: {document}")).collect::<Vec<_>>()
    }else{documents.to_vec()};
    let Some(vectors)=embed(&inputs).await else{
        return ((0..documents.len()).map(|i|(0..documents.len()).map(|j|lexical(i,j)).collect()).collect(),
            "lexical-offline-fallback");
    };
    let matrix=(0..documents.len()).map(|i|(0..documents.len()).map(|j|{
        let dense=((cosine(&vectors[i],&vectors[j])+1.0)*0.5).clamp(0.0,1.0);
        dense*0.7+lexical(i,j)*0.3
    }).collect()).collect();
    (matrix,"local-embedding+dense-lexical")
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

    #[tokio::test]
    async fn short_generic_prompts_do_not_trigger_semantic_matches() {
        let docs=vec!["오늘은 날씨가 맑다".to_string(),"데이터베이스 연결 설정".to_string()];
        let (scores,method)=scores("continue",&docs).await;
        assert_eq!(method,"lexical-short-query");
        assert_eq!(scores,vec![0.0,0.0]);
    }

    #[tokio::test]
    async fn pairwise_memory_scores_are_symmetric_and_separate_topics() {
        let documents=vec![
            "서버 배포 뒤 로그와 상태를 확인한다".to_string(),
            "배포한 서버 상태와 로그를 점검한다".to_string(),
            "김치 양념을 만들고 배추를 숙성한다".to_string(),
        ];
        let (scores,method)=pairwise_scores(&documents).await;
        assert_eq!(scores.len(),3);
        assert_eq!(scores[0].len(),3);
        assert!((scores[0][1]-scores[1][0]).abs()<1e-9);
        assert!(scores[0][1]>scores[0][2],"{method}: {scores:?}");
        assert!(matches!(method,"local-embedding+dense-lexical"|"lexical-offline-fallback"));
    }

    #[test]
    fn cross_encoder_results_map_back_to_the_original_candidate_indexes() {
        let result=parse_rerank_results(&json!({"results":[
            {"index":1,"relevance_score":0.91},{"index":0,"relevance_score":0.22}
        ]}),&[4,2],6).unwrap();
        assert_eq!(result[2],0.91);
        assert_eq!(result[4],0.22);
        assert_eq!(result[0],0.0);
    }

    #[test]
    fn embedding_vectors_and_request_lengths_are_bounded() {
        assert!(normalized_vector(&json!([])).is_none());
        assert!(normalized_vector(&json!([0,0])).is_none());
        assert!(normalized_vector(&json!(vec![1;MAX_VECTOR_DIM+1])).is_none());
        let a=normalized_vector(&json!([1e300,1e300])).unwrap();
        let b=normalized_vector(&json!([1e-300,1e-300])).unwrap();
        assert!((cosine(&a,&b)-1.0).abs()<1e-12);
        let long=format!("{}끝","한".repeat(5000));
        let bounded=bounded_text(&long);
        assert_eq!(bounded.chars().count(),4096);
        assert!(bounded.ends_with("끝"));
    }

    #[test]
    fn negative_cross_encoder_logits_cannot_rank_below_unscored_documents() {
        let result=parse_rerank_results(&json!({"results":[
            {"index":0,"score":-3.0},{"index":1,"score":-1.0}
        ]}),&[1,2],3).unwrap();
        assert!(result[2]>result[1]&&result[1]>result[0]);
    }

    #[test]
    fn incomplete_or_duplicate_reranking_does_not_replace_dense_scores() {
        assert!(parse_rerank_results(&json!({"results":[{"index":0,"score":0.8}]}),&[0,1],2).is_none());
        assert!(parse_rerank_results(&json!({"results":[{"index":0,"score":0.8},{"index":0,"score":0.1}]}),&[0,1],2).is_none());
    }

    #[test]
    fn reranking_is_local_only_and_skipped_for_confident_rankings() {
        assert_eq!(local_reranker_endpoint("http://127.0.0.1:8081/v1").as_deref(),Some("http://127.0.0.1:8081/v1/reranking"));
        assert!(local_reranker_endpoint("https://example.com").is_none());
        assert!(local_reranker_endpoint("http://localhost/v1?target=remote").is_none());
        assert!(local_reranker_endpoint("http://localhost/v1#fragment").is_none());
        assert_eq!(local_reranker_endpoint("http://[::1]:8081/v1").as_deref(),Some("http://[::1]:8081/v1/reranking"));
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
