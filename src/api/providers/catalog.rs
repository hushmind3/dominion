//! catalog implementation; owned by the providers API facade.
use super::*;

// Share one 24-hour snapshot across public provider and model browsing.
// The async fetch lock also coalesces simultaneous cold-cache requests: the
// models.dev API is one large JSON document, not a per-provider endpoint.
pub(crate) static MODELS_DEV_DOCUMENT:OnceLock<Mutex<Option<(Instant,Arc<Value>)>>>=OnceLock::new();
pub(crate) static MODELS_DEV_FETCH:tokio::sync::Mutex<()>=tokio::sync::Mutex::const_new(());
pub(crate) const MAX_MODELS_DEV_BYTES:usize=32*1024*1024;
pub(crate) const MAX_OPENROUTER_CATALOG_BYTES:usize=16*1024*1024;
pub(crate) fn models_dev_document_cache()->&'static Mutex<Option<(Instant,Arc<Value>)>>{
    MODELS_DEV_DOCUMENT.get_or_init(||Mutex::new(None))
}
pub(crate) fn fresh_models_dev_document(cache:&Option<(Instant,Arc<Value>)>)->Option<Arc<Value>>{
    cache.as_ref().and_then(|(fetched,document)|{
        (fetched.elapsed()<Duration::from_secs(86_400)).then(||Arc::clone(document))
    })
}
pub(crate) fn cached_models_dev_document()->Option<Arc<Value>>{
    let cache=models_dev_document_cache().lock().ok()?;
    fresh_models_dev_document(&cache)
}
pub(crate) async fn load_models_dev_document()->Result<Arc<Value>,String>{
    if let Some(document)=cached_models_dev_document(){return Ok(document);}
    let _fetch_guard=MODELS_DEV_FETCH.lock().await;
    // Another request may have populated the cache while we awaited the lock.
    if let Some(document)=cached_models_dev_document(){return Ok(document);}
    let client=reqwest::Client::builder().timeout(Duration::from_secs(25))
        .build().map_err(|error|error.to_string())?;
    let response=client.get("https://models.dev/api.json").send().await
        .map_err(|error|error.to_string())?;
    if !response.status().is_success(){
        return Err(format!("공개 카탈로그 HTTP {}",response.status()));
    }
    let document=Arc::new(crate::integrations::network::read_bounded_json(
        response,MAX_MODELS_DEV_BYTES,"models.dev catalog").await?);
    if let Ok(mut cache)=models_dev_document_cache().lock(){
        *cache=Some((Instant::now(),Arc::clone(&document)));
    }
    Ok(document)
}

/// Read-only public model directory. Neither endpoint nor cache depends on
/// a connected provider or its API key; authorization remains a separate action.
pub(crate) fn public_models_from_metadata(provider: &Value) -> Vec<Value> {
    let mut result = provider["models"].as_object().into_iter().flatten()
        .filter_map(|(id, model)| {
            let id = model["id"].as_str().filter(|value| !value.trim().is_empty())
                .unwrap_or(id.as_str());
            if id.is_empty() { return None; }
            Some(json!({
                "id": id,
                "name": model["name"].as_str().filter(|name| !name.is_empty()).unwrap_or(id),
                "context": model["limit"]["context"].as_u64(),
                "reasoning": model["reasoning"].as_bool(),
                "toolCall": model["tool_call"].as_bool()
            }))
        })
        .collect::<Vec<_>>();
    result.sort_by(|a,b| a["name"].as_str().unwrap_or("").cmp(b["name"].as_str().unwrap_or("")));
    result
}

// A saved cloud provider with no credential can still display read-only
// public metadata. Match its exact API endpoint, not an arbitrary name or host.
pub(crate) fn public_models_for_endpoint(document:&Value, base:&str)->Option<Vec<Value>>{
    let target=base.trim().trim_end_matches('/');
    if target.is_empty(){return None;}
    let provider=document.as_object()?.values()
        .filter(|entry|entry["api"].as_str()
            .is_some_and(|api|api.trim().trim_end_matches('/').eq_ignore_ascii_case(target)))
        .max_by_key(|entry|entry["models"].as_object().map_or(0,|models|models.len()))?;
    let mut models=public_models_from_metadata(provider);
    if models.is_empty(){return None;}
    for model in &mut models{
        model["free"]=Value::Null;
        model["freeStatus"]=json!("unknown");
        model["catalogSource"]=json!("models.dev");
    }
    Some(models)
}

pub async fn public_catalog_models(
    State(state): State<AppState>, Path(provider_id): Path<String>
) -> Json<Value> {
    if provider_id.is_empty() || provider_id.len()>128
        || !provider_id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte,b'-'|b'_'|b'.'))
    {
        return Json(json!({"models":[],"error":"업체 ID가 올바르지 않습니다."}));
    }
    let id=provider_id.to_ascii_lowercase();
    let cached=state.store.get("provider_catalog_models",&id);
    if let Some(record)=&cached {
        let fresh=record["fetchedAt"].as_str()
            .and_then(|value|chrono::DateTime::parse_from_rfc3339(value).ok())
            .is_some_and(|time|(chrono::Utc::now()-time.with_timezone(&chrono::Utc)).num_seconds()<86_400);
        if fresh {return Json(json!({"providerId":id,"models":record["models"],"cached":true}));}
    }
    let result=async {
        let data=load_models_dev_document().await?;
        let provider=data.get(&id).ok_or("공개 카탈로그에서 해당 업체를 찾지 못했습니다.")?;
        Ok::<Vec<Value>,String>(public_models_from_metadata(provider))
    }.await;
    match result {
        Ok(models)=>{
            let record=json!({"id":id,"fetchedAt":chrono::Utc::now().to_rfc3339(),"models":models});
            state.store.put("provider_catalog_models",&record);
            Json(json!({"providerId":id,"models":models,"cached":false}))
        }
        Err(error)=>Json(json!({
            "providerId":id,
            "models":cached.as_ref().map(|value|value["models"].clone()).unwrap_or_else(||json!([])),
            "cached":cached.is_some(),
            "error":format!("공개 모델 목록을 새로 가져오지 못했습니다. {}", crate::plain::error(&error.to_string()))
        }))
    }
}

/// OpenRouter publishes a public catalog. Showing free-model names never
/// needs the user's OpenRouter API key; actual chat calls still require auth.
pub(crate) fn public_openrouter_free_models(value: &Value) -> Vec<Value> {
    let mut models=value["data"].as_array().into_iter().flatten()
        .filter_map(|model| {
            let id=model["id"].as_str()?;
            if !id.ends_with(":free") {return None;}
            let zero=|field:&str|model["pricing"][field].as_str()
                .and_then(|price|price.parse::<f64>().ok())
                .is_some_and(|price|price==0.0);
            if !zero("prompt")||!zero("completion") {return None;}
            if model["architecture"]["output_modalities"].as_array()
                .is_some_and(|modalities|!modalities.iter().any(|mode|mode.as_str()==Some("text")))
            {return None;}
            Some(json!({
                "id":id,
                "name":model["name"].as_str().unwrap_or(id),
                "context":model["context_length"].as_u64(),
            }))
        })
        .collect::<Vec<_>>();
    models.sort_by(|a,b|a["name"].as_str().unwrap_or("").cmp(b["name"].as_str().unwrap_or("")));
    models
}
pub async fn public_openrouter_free_catalog(State(state):State<AppState>)->Json<Value>{
    let cached=state.store.get("public_free_models","openrouter");
    if let Some(record)=&cached {
        let fresh=record["fetchedAt"].as_str()
            .and_then(|value|chrono::DateTime::parse_from_rfc3339(value).ok())
            .is_some_and(|time|(chrono::Utc::now()-time.with_timezone(&chrono::Utc)).num_seconds()<21_600);
        if fresh{return Json(json!({"models":record["models"],"cached":true}));}
    }
    let result=async{
        let client=reqwest::Client::builder().timeout(Duration::from_secs(20))
            .build().map_err(|error|error.to_string())?;
        let response=client.get("https://openrouter.ai/api/v1/models").send().await
            .map_err(|error|error.to_string())?;
        if !response.status().is_success(){return Err(format!("OpenRouter HTTP {}",response.status()));}
        let body=crate::integrations::network::read_bounded_json(
            response,MAX_OPENROUTER_CATALOG_BYTES,"OpenRouter catalog").await?;
        Ok::<Vec<Value>,String>(public_openrouter_free_models(&body))
    }.await;
    match result {
        Ok(models)=>{
            let record=json!({"id":"openrouter","fetchedAt":chrono::Utc::now().to_rfc3339(),"models":models});
            state.store.put("public_free_models",&record);
            Json(json!({"models":models,"cached":false}))
        }
        Err(error)=>Json(json!({
            "models":cached.as_ref().map(|value|value["models"].clone()).unwrap_or_else(||json!([])),
            "cached":cached.is_some(),
            "error":format!("무료 모델 목록을 불러오지 못했습니다. {}", crate::plain::error(&error.to_string()))
        }))
    }
}


pub(crate) fn codex_model() -> String {
    if let Some(path) = codex_home_file("config.toml") {
        if let Ok(text) = read_limited_utf8(path, MAX_CODEX_CONFIG_BYTES) {
            for line in text.lines() {
                let line = line.trim();
                if let Some(value) = line.strip_prefix("model = ") {
                    let model = value.trim().trim_matches('"');
                    if !model.is_empty() {
                        return model.to_string();
                    }
                }
            }
        }
    }
    "gpt-6.1-sol".to_string()
}

/// Public provider catalog backed by models.dev. The cache keeps the Models
/// tab usable offline and avoids hammering the upstream on every visit.
pub async fn provider_catalog(State(state): State<AppState>) -> Json<Value> {
    let cached = state.store.get("provider_catalog", "models.dev");
    if let Some(cached) = &cached {
        let fresh = cached["fetchedAt"]
            .as_str()
            .and_then(|text| chrono::DateTime::parse_from_rfc3339(text).ok())
            .is_some_and(|time| {
                (chrono::Utc::now() - time.with_timezone(&chrono::Utc)).num_seconds() < 86_400
            });
        if fresh {
            return Json(json!({
                "providers":cached["providers"],
                "cached":true
            }));
        }
    }
    // Same 24h coalesced models.dev snapshot as the individual public
    // provider model browser. One cold fetch serves both UI tabs.
    let fetched = load_models_dev_document().await;
    let data = match fetched {
        Ok(data) => data,
        Err(error) => {
            if let Some(cached) = cached {
                return Json(json!({
                    "providers":cached["providers"],
                    "cached":true,
                    "error":format!("최신 목록을 불러오지 못했습니다. {}", crate::plain::error(&error.to_string()))
                }));
            }
            return Json(json!({"providers":[],"error":format!("공개 목록을 불러오지 못했습니다. {}", crate::plain::error(&error.to_string()))}));
        }
    };
    let mut providers = Vec::new();
    for (id, item) in data.as_object().into_iter().flatten() {
        let Some(api) = item["api"].as_str().filter(|value| !value.is_empty()) else {
            continue;
        };
        let models = item["models"].as_object().map(|models| models.len()).unwrap_or(0);
        if models == 0 {
            continue;
        }
        providers.push(json!({
            "id":id,
            "name":item["name"].as_str().unwrap_or(id),
            "api":api,
            "models":models,
            "env":item["env"],
            "doc":item["doc"],
        }));
    }
    providers.sort_by(|a, b| {
        a["name"]
            .as_str()
            .unwrap_or("")
            .cmp(b["name"].as_str().unwrap_or(""))
    });
    providers.truncate(300);
    let record = json!({
        "id":"models.dev",
        "fetchedAt":chrono::Utc::now().to_rfc3339(),
        "providers":providers
    });
    state.store.put("provider_catalog", &record);
    Json(json!({"providers":record["providers"],"cached":false}))
}

/// Refreshes every enabled provider's model catalogue and stores the
/// free/paid/unknown classification with a timestamp. Runs on demand and from
/// the background scheduler; the Models page reads the cached result.
pub async fn refresh_free_catalog(state: &AppState) -> Value {
    let lock = "free-catalog-refresh";
    if !state.begin_session(lock) {
        return state
            .store
            .get("free_catalog", "catalog")
            .unwrap_or_else(|| json!({"id":"catalog","status":"running","providers":[]}));
    }
    let _guard = state.session_guard(lock);
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
    {
        Ok(client) => client,
        Err(error) => return json!({"id":"catalog","status":"error","error":crate::plain::error(&error.to_string())}),
    };
    let port = state.config.port;
    let mut providers = Vec::new();
    let (mut free, mut paid, mut unknown) = (0u64, 0u64, 0u64);
    for provider in state.store.all("provider") {
        if provider["enabled"].as_bool() == Some(false) {
            continue;
        }
        let Some(id) = provider["id"].as_str() else {
            continue;
        };
        let name = provider["name"].as_str().unwrap_or(id);
        let url = format!("http://127.0.0.1:{port}/api/providers/{id}/models");
        match client.get(&url).send().await {
            Ok(response) if response.status().is_success() => {
                let models=crate::integrations::network::read_bounded_json(
                    response,8*1024*1024,"Provider free catalog").await
                    .ok().and_then(|value|serde_json::from_value::<Vec<Value>>(value).ok())
                    .unwrap_or_default();
                let mut rows = Vec::new();
                for model in models {
                    match model["freeStatus"].as_str() {
                        Some("free") => free += 1,
                        Some("paid") => paid += 1,
                        _ => unknown += 1,
                    }
                    rows.push(json!({
                        "id":model["id"],
                        "free":model["free"],
                        "freeStatus":model["freeStatus"],
                        "freeSource":model["freeSource"],
                    }));
                }
                providers.push(json!({
                    "providerId":id,"providerName":name,"reachable":true,
                    "models":rows
                }));
            }
            Ok(response) => {
                providers.push(json!({
                    "providerId":id,"providerName":name,"reachable":false,
                    "error":format!("HTTP {}",response.status()),"models":[]
                }));
            }
            Err(error) => {
                providers.push(json!({
                    "providerId":id,"providerName":name,"reachable":false,
                    "error":error.to_string(),"models":[]
                }));
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let record = json!({
        "id":"catalog",
        "status":"ready",
        "updatedAt":chrono::Utc::now().to_rfc3339(),
        "providers":providers,
        "counts":{"free":free,"paid":paid,"unknown":unknown},
    });
    state.store.put("free_catalog", &record);
    record
}

pub async fn free_catalog(State(state): State<AppState>) -> Json<Value> {
    Json(
        state
            .store
            .get("free_catalog", "catalog")
            .unwrap_or_else(|| {
                json!({
                    "id":"catalog","status":"empty","providers":[],
                    "counts":{"free":0,"paid":0,"unknown":0}
                })
            }),
    )
}

pub async fn free_catalog_refresh(State(state): State<AppState>) -> Json<Value> {
    Json(refresh_free_catalog(&state).await)
}
