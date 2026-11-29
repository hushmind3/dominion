//! Hybrid semantic and lexical retrieval for conversation context.
//!
//! Local dense retrieval with Korean-aware lexical matching. When configured,
//! a local llama.cpp cross-encoder is invoked only for ambiguous top results.
use serde_json::{json, Value};
use std::{
    collections::{hash_map::DefaultHasher, BTreeMap, BTreeSet, VecDeque},
    hash::{Hash, Hasher},
    sync::{Mutex, OnceLock},
    time::Duration,
};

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

const EMBEDDING_CACHE_CAP:usize=8192;
#[derive(Default)]
struct EmbeddingCache{
    values:BTreeMap<(String,u64),Vec<f64>>,
    insertions:VecDeque<(String,u64)>,
}
impl EmbeddingCache{
    fn get(&self,key:&(String,u64))->Option<&Vec<f64>>{
        self.values.get(key)
    }
    fn insert(&mut self,key:(String,u64),embedding:Vec<f64>){
        if !self.values.contains_key(&key){
            self.insertions.push_back(key.clone());
        }
        self.values.insert(key,embedding);
        while self.values.len()>EMBEDDING_CACHE_CAP{
            if let Some(old)=self.insertions.pop_front(){
                self.values.remove(&old);
            }else{break;}
        }
    }
}
fn cache() -> &'static Mutex<EmbeddingCache>{
    static CACHE: OnceLock<Mutex<EmbeddingCache>>=OnceLock::new();
    CACHE.get_or_init(||Mutex::new(EmbeddingCache::default()))
}

/// Check a complete provider batch before caching any vector. A malformed
/// row cannot poison future retrieval or turn into an unrelated 0.0 score.
fn decode_vectors(payload:&Value,expected:usize)->Option<Vec<Vec<f64>>>{
    let rows=payload["embeddings"].as_array()?;
    if rows.len()!=expected{return None;}
    let mut dimensions=None;
    let mut output=Vec::with_capacity(rows.len());
    for row in rows{
        let numbers=row.as_array()?;
        if numbers.is_empty()||numbers.len()>4096{return None;}
        match dimensions{
            Some(d) if d!=numbers.len()=>return None,
            None=>dimensions=Some(numbers.len()),
            _=>{},
        }
        let vector=numbers.iter().map(Value::as_f64)
            .collect::<Option<Vec<_>>>()?;
        if vector.iter().any(|number|!number.is_finite()){return None;}
        output.push(vector);
    }
    Some(output)
}
fn text_key(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

fn lexical_terms(text: &str) -> BTreeSet<String> {
    let mut terms = BTreeSet::new();
    for token in text.to_lowercase().split(|ch: char| !ch.is_alphanumeric()) {
        let chars = token.chars().collect::<Vec<_>>();
        if chars.len() < 2 {
            continue;
        }
        terms.insert(format!("w:{token}"));
        if chars.iter().any(|ch| ('가'..='힣').contains(ch)) {
            for pair in chars.windows(2) {
                terms.insert(format!("g:{}", pair.iter().collect::<String>()));
            }
        }
    }
    let compact = text
        .to_lowercase()
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect::<Vec<_>>();
    for gram in compact.windows(3) {
        terms.insert(format!("c:{}", gram.iter().collect::<String>()));
    }
    terms
}

fn cosine(left: &[f64], right: &[f64]) -> f64 {
    if left.len() != right.len() || left.is_empty() {
        return -1.0;
    }
    let dot = left.iter().zip(right).map(|(a, b)| a * b).sum::<f64>();
    let l = left.iter().map(|v| v * v).sum::<f64>().sqrt();
    let r = right.iter().map(|v| v * v).sum::<f64>().sqrt();
    if l == 0.0 || r == 0.0 {
        -1.0
    } else {
        dot / (l * r)
    }
}

async fn embed(texts: &[String]) -> Option<Vec<Vec<f64>>> {
    if texts.is_empty() {
        return Some(Vec::new());
    }
    let model = std::env::var("DOMINION_EMBEDDING_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.into());
    let mut result = vec![None; texts.len()];
    let mut missing = Vec::new();
    let mut missing_indexes = Vec::new();
    {
        let cached = cache().lock().ok()?;
        for (index, text) in texts.iter().enumerate() {
            if let Some(vector) = cached.get(&(model.clone(), text_key(text))) {
                result[index] = Some(vector.clone());
            } else {
                missing.push(text.clone());
                missing_indexes.push(index);
            }
        }
    }
    if missing.is_empty() {
        return result.into_iter().collect();
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
        .ok()?;
    let bounded = missing
        .iter()
        .map(|text| {
            let chars = text.chars().collect::<Vec<_>>();
            if chars.len() <= 4096 {
                text.clone()
            } else {
                format!(
                    "{} … {}",
                    chars.iter().take(3072).collect::<String>(),
                    chars
                        .iter()
                        .rev()
                        .take(1024)
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect::<String>()
                )
            }
        })
        .collect::<Vec<_>>();
    let response = client
        .post(OLLAMA_EMBED)
        .json(&json!({"model":model,"input":bounded}))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let payload:Value=response.json().await.ok()?;
    let decoded=decode_vectors(&payload,missing_indexes.len())?;
    let mut cache=cache().lock().ok()?;
    for (index,vector) in missing_indexes.into_iter().zip(decoded){
        cache.insert((model.clone(),text_key(&texts[index])),vector.clone());
        result[index]=Some(vector);
    }
    result.into_iter().collect()
}

async fn adaptive_rerank(query: &str, documents: &[String], scores: &[f64]) -> Option<Vec<f64>> {
    let base = std::env::var("DOMINION_RERANK_URL").ok()?;
    let endpoint = local_reranker_endpoint(&base)?;
    let mut order = (0..scores.len()).collect::<Vec<_>>();
    order.sort_by(|a, b| scores[*b].total_cmp(&scores[*a]).then(a.cmp(b)));
    if !needs_reranking(scores, &order) {
        return None;
    }
    let candidates = order.iter().take(32).copied().collect::<Vec<_>>();
    let body = json!({"query":query,"documents":candidates.iter().map(|i|&documents[*i]).collect::<Vec<_>>(),"top_n":candidates.len()});
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
        .ok()?;
    let response = client.post(endpoint).json(&body).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let payload: Value = response.json().await.ok()?;
    parse_rerank_results(&payload, &candidates, scores)
}

fn local_reranker_endpoint(base: &str) -> Option<String> {
    let url = reqwest::Url::parse(base).ok()?;
    let host = url.host_str()?;
    let local = host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    if !local
        || !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    Some(format!("{}/reranking", base.trim_end_matches('/')))
}

fn needs_reranking(scores: &[f64], order: &[usize]) -> bool {
    order.len() >= 2 && scores[order[0]] - scores[order[1]] < 0.12
}

fn parse_rerank_results(payload: &Value, candidates: &[usize], first_stage: &[f64]) -> Option<Vec<f64>> {
    // Cross-encoder scores are not calibrated against cosine+lexical scores.
    // Assign the candidate's original first-stage score *slots* according
    // to the rerank ordering. This preserves the global score distribution,
    // protects candidates omitted from the local top-32 window, and avoids
    // zeroing or demoting unrelated memories in a large corpus.
    if candidates.is_empty() {return None;}
    let results = payload["results"].as_array()?;
    if results.len()!=candidates.len(){return None;}
    if candidates.iter().any(|index|*index>=first_stage.len()) {return None;}
    let mut ids=std::collections::HashSet::new();
    let mut ordered=Vec::with_capacity(results.len());
    for result in results{
        let local=usize::try_from(result["index"].as_u64()?).ok()?;
        let global=*candidates.get(local)?;
        let relevance=result.get("relevance_score")
            .or_else(||result.get("score"))?.as_f64()?;
        if !relevance.is_finite()||!ids.insert(local){return None;}
        ordered.push((global,relevance));
    }
    if ordered.len()!=candidates.len(){return None;}
    ordered.sort_by(|a,b|b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut slots=candidates.iter().map(|i|first_stage[*i]).collect::<Vec<_>>();
    slots.sort_by(|a,b|b.total_cmp(a));
    let mut output=first_stage.to_vec();
    for (rank,((index,_),score)) in ordered.into_iter().zip(slots.iter().copied()).enumerate(){
        // Equal first-stage scores otherwise erase the cross-encoder's
        // verdict completely. Break only candidate ties, without touching
        // any unselected memory's original score.
        let tied=(rank>0&&slots[rank-1]==score)
            ||(rank+1<slots.len()&&slots[rank+1]==score);
        output[index]=if tied{
            score+(slots.len()-rank) as f64*1e-12
        }else{score};
    }
    Some(output)
}

/// Return dense+lexical relevance scores. A configured local cross-encoder
/// replaces the ordering only when the first-stage margin is uncertain.
pub(crate) async fn scores(query: &str, documents: &[String]) -> (Vec<f64>, &'static str) {
    let query_terms = lexical_terms(query);
    let terms = documents
        .iter()
        .map(|text| lexical_terms(text))
        .collect::<Vec<_>>();
    let lexical = terms
        .iter()
        .map(|document| {
            if query_terms.is_empty() {
                0.0
            } else {
                query_terms.intersection(document).count() as f64
                    / (query_terms.len() as f64 * document.len().max(1) as f64).sqrt()
            }
        })
        .collect::<Vec<_>>();
    // Generic short prompts produce weak semantic matches; lexical retrieval
    // is more precise until the query expresses enough intent.
    let intent_units = query
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|unit| unit.chars().count() >= 2)
        .count();
    if intent_units < 2 && query.chars().count() < 12 {
        return (lexical, "lexical-short-query");
    }
    let model = std::env::var("DOMINION_EMBEDDING_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.into());
    let inputs = embedding_inputs(&model, query, documents);
    let Some(vectors) = embed(&inputs).await else {
        return (lexical, "lexical-fallback");
    };
    let query_vector = &vectors[0];
    let semantic = vectors
        .iter()
        .skip(1)
        .map(|vector| cosine(query_vector, vector))
        .collect::<Vec<_>>();
    let fused = semantic
        .iter()
        .enumerate()
        .map(|(i, score)| {
            let dense = ((score + 1.0) * 0.5).clamp(0.0, 1.0);
            dense * 0.7 + lexical[i] * 0.3
        })
        .collect::<Vec<_>>();
    if let Some(reranked) = adaptive_rerank(query, documents, &fused).await {
        return (reranked, "local-embedding+local-cross-encoder-adaptive");
    }
    (fused, "local-embedding+dense-lexical-calibrated")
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

    fn lexical_fallback_is_korean_spacing_resistant_and_ignores_unrelated_text() {
        let query = "데이터베이스 연결";
        let docs = vec![
            "데이터 베이스에 다시 연결".to_string(),
            "산책 경로를 정리".to_string(),
        ];
        let q = lexical_terms(query);
        let first = lexical_terms(&docs[0]);
        let second = lexical_terms(&docs[1]);
        assert!(q.intersection(&first).count() > q.intersection(&second).count());
    }

    #[tokio::test]
    async fn short_generic_prompts_do_not_trigger_semantic_matches() {
        let docs = vec![
            "오늘은 날씨가 맑다".to_string(),
            "데이터베이스 연결 설정".to_string(),
        ];
        let (scores, method) = scores("continue", &docs).await;
        assert_eq!(method, "lexical-short-query");
        assert_eq!(scores, vec![0.0, 0.0]);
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
    fn vector_cache_eviction_does_not_discard_all_active_embeddings(){
        let mut cache=EmbeddingCache::default();
        for index in 0..(EMBEDDING_CACHE_CAP+3){
            cache.insert(("fixture".into(),index as u64),vec![index as f64]);
        }
        assert_eq!(cache.values.len(),EMBEDDING_CACHE_CAP);
        assert!(cache.get(&("fixture".into(),0)).is_none());
        assert!(cache.get(&("fixture".into(),1)).is_none());
        assert_eq!(cache.get(&("fixture".into(),(EMBEDDING_CACHE_CAP+2) as u64))
            .unwrap().len(),1);
    }

    #[test]
    fn embedding_batch_rejects_ragged_empty_and_malformed_vectors(){
        assert!(decode_vectors(&json!({"embeddings":[[1.0,0.1],[0.7,0.3]]}),2).is_some());
        for value in [
            json!({"embeddings":[[1.0],[0.0,2.0]]}),
            json!({"embeddings":[[],[]]}),
            json!({"embeddings":[[0.4,"invalid"],[0.1,0.2]]}),
            json!({"embeddings":[[0.4,0.2]]})
        ]{
            assert!(decode_vectors(&value,2).is_none(),"{value}");
        }
    }

    #[test]
    fn cross_encoder_only_reorders_candidate_slots_without_zeroing_unseen_memories() {
        let base=[0.1,0.2,0.30,0.40,0.50,0.60];
        let result = parse_rerank_results(
            &json!({"results":[
                {"index":1,"relevance_score":0.91},{"index":0,"relevance_score":0.22}
            ]}),
            &[4,2],
            &base
        ).unwrap();
        assert_eq!(result[2],0.50);
        assert_eq!(result[4],0.30);
        for index in [0,1,3,5]{
            assert_eq!(result[index],base[index],
                "unselected first-stage memory score must be untouched");
        }
    }

    #[test]
    fn cross_encoder_breaks_equal_first_stage_ties_in_semantic_order(){
        let reranked=parse_rerank_results(&json!({"results":[
            {"index":1,"score":0.9},{"index":0,"score":0.1}
        ]}),&[0,1],&[0.5,0.5,0.4]).unwrap();
        assert!(reranked[1]>reranked[0]);
        assert_eq!(reranked[2],0.4);
    }

    #[test]
    fn cross_encoder_rejects_partial_duplicate_and_nonfinite_results(){
        let base=[0.35,0.45,0.55];
        let candidates=[2,1];
        for payload in [
            json!({"results":[{"index":0,"score":0.9}]}),
            json!({"results":[{"index":0,"score":0.9},{"index":0,"score":0.8}]}),
            json!({"results":[{"index":0,"score":0.9},{"index":99,"score":0.8}]}),
            json!({"results":[{"index":0,"score":0.9},{"index":1,"score":"NaN"}]})
        ]{
            assert!(parse_rerank_results(&payload,&candidates,&base).is_none(),
                "malformed reranking must retain original retrieval");
        }
    }

    #[test]
    fn reranking_is_local_only_and_skipped_for_confident_rankings() {
        assert_eq!(
            local_reranker_endpoint("http://127.0.0.1:8081/v1").as_deref(),
            Some("http://127.0.0.1:8081/v1/reranking")
        );
        assert!(local_reranker_endpoint("https://example.com").is_none());
        assert!(!needs_reranking(&[0.9, 0.5], &[0, 1]));
        assert!(needs_reranking(&[0.7, 0.69], &[0, 1]));
    }

    #[tokio::test]
    async fn configured_local_cross_encoder_reranks_ambiguous_candidates() {
        if std::env::var("DOMINION_RERANK_URL").is_err() {
            return;
        }
        let docs = vec![
            "오늘 날씨가 맑고 산책하기 좋습니다.".to_string(),
            "데이터베이스 연결이 끊겼을 때 재접속 설정을 확인하세요.".to_string(),
        ];
        let ranked = adaptive_rerank("데이터베이스 연결 설정 방법", &docs, &[0.51, 0.50])
            .await
            .unwrap();
        assert!(
            ranked[1] > ranked[0],
            "cross-encoder failed to promote the relevant candidate: {ranked:?}"
        );
    }
}
