//! provider management implementation; owned by the providers API facade.
use super::*;

pub(crate) fn needs_account_discovery(provider: &Value) -> bool {
    provider["accountId"].as_str().unwrap_or("").trim().is_empty()
        && provider["baseUrl"].as_str().is_some_and(|url| {
            url.contains("ACCOUNT_ID") || url.contains("{accountId}")
        })
}

/// Cloudflare lets a token list every account it can see, so the owner never
/// has to hunt for the account ID by hand. Any other provider with a
/// placeholder URL is left untouched.
pub(crate) async fn discover_cloudflare_account(api_key: &str) -> Option<String> {
    if api_key.is_empty() {
        return None;
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let response = client
        .get("https://api.cloudflare.com/client/v4/accounts")
        .header("Authorization", format!("Bearer {api_key}"))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let value=crate::integrations::network::read_bounded_json(
        response,2*1024*1024,"Cloudflare account list").await.ok()?;
    value["result"].as_array()?.iter()
        .find_map(|account| account["id"].as_str().map(str::to_string))
}

pub async fn list_providers(State(state): State<AppState>) -> Json<Value> {
    // A workspace read must not call external account APIs or rewrite settings.
    Json(json!(state.store.all("provider").into_iter()
        .map(|provider| public_provider(&state, provider)).collect::<Vec<_>>()))
}

pub(crate) fn connection_error(error_value: ConnectionError) -> Response {
    let (status, message) = match error_value {
        ConnectionError::Invalid(message) => (StatusCode::BAD_REQUEST, message),
        ConnectionError::Missing => (StatusCode::NOT_FOUND, "API 연결을 찾을 수 없습니다.".into()),
        ConnectionError::Changed => (StatusCode::CONFLICT, "다른 곳에서 연결 정보가 변경되었습니다. 입력한 내용을 유지하고 최신 설정을 확인하세요.".into()),
        ConnectionError::Storage(message) => {
            // Storage diagnostics belong in logs, never in a connection secret response.
            eprintln!("Provider connection storage: {message}");
            (StatusCode::INTERNAL_SERVER_ERROR, "API 연결을 저장할 수 없습니다.".into())
        },
    };
    error(status, &message)
}

pub async fn save_provider(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let mut draft = match ConnectionDraft::parse(&state, &body) {
        Ok(draft) => draft,
        Err(message) => return connection_error(message),
    };
    if needs_account_discovery(&draft.record) {
        if let Some(account) = discover_cloudflare_account(&draft.discovery_key(&state)).await {
            draft.record["accountId"] = json!(account);
        }
    }
    match draft.commit(&state) {
        Ok(saved) => Json(saved).into_response(),
        Err(message) => connection_error(message),
    }
}

pub async fn delete_provider(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match connections::remove(&state, &id) {
        Ok(()) => Json(json!({"ok":true})).into_response(),
        Err(message) => connection_error(message),
    }
}

/// Returns (free?, source). `None` means the provider did not publish enough
/// information to decide; the UI must show "확인 필요", never a fake FREE.
pub(crate) fn model_free_status(
    _provider: &Value,
    kind: &str,
    base: &str,
    item: &Value,
    id: &str,
) -> (Option<bool>, &'static str) {
    // Local runtimes on their standard ports are free. Any other localhost
    // proxy may front a paid provider, so it is not automatically free.
    if kind == "ollama" || base.contains(":11434") || base.contains(":1234") {
        return (Some(true), "local-runtime");
    }
    if base.contains("z.ai") {
        return (
            Some(matches!(id, "glm-4.7-flash" | "glm-4.5-flash" | "glm-4.6v-flash")),
            "z.ai-free-list",
        );
    }
    if base.contains("oai.endpoints.kepler.ai.cloud.ovh.net") {
        return (Some(true), "ovh-free-endpoint");
    }
    // Groq's Free Plan has per-model rate limits. /models lists the models
    // accessible to the key, not a "free-only" catalog.
    // Source: https://console.groq.com/docs/rate-limits
    if base.contains("api.groq.com") {
        return (
            if matches!(
                id,
                "openai/gpt-oss-120b"
                    | "openai/gpt-oss-20b"
                    | "openai/gpt-oss-safeguard-20b"
                    | "qwen/qwen3.8-27b"
            ) {
                Some(true)
            } else {
                None
            },
            "groq-free-list",
        );
    }
    // Cloudflare Workers Free includes 10,000 Neurons per day shared across
    // supported models. The catalogue does not publish per-model free status,
    // so only models confirmed by the official pricing page are FREE; the
    // rest are "unknown", never a guessed FREE.
    if base.contains("api.cloudflare.com") && base.contains("/ai/") {
        if !id.starts_with("@cf/") {
            return (Some(false), "not-workers-ai");
        }
        if matches!(
            id,
            "@cf/moonshotai/kimi-k2.6"
                | "@cf/moonshotai/kimi-k2.7-code"
                | "@cf/zai-org/glm-5.2"
                | "@cf/zai-org/glm-5.3"
                | "@cf/zai-org/glm-5.3-flash"
                | "@cf/deepseek-ai/deepseek-v4-flash-0731"
                | "@cf/deepseek-ai/deepseek-v4-pro-0813"
        ) {
            return (Some(false), "cloudflare-paid-only");
        }
        if matches!(
            id,
            "@cf/zai-org/glm-4.7-flash"
                | "@cf/google/gemma-4-26b-a4b-it"
                | "@cf/nvidia/nemotron-3-120b-a12b"
                | "@cf/deepseek-ai/deepseek-v4.1-flash-1017"
        ) {
            return (Some(true), "cloudflare-confirmed-free");
        }
        return (None, "cloudflare-no-free-metadata");
    }
    if base.contains("127.0.0.1:31415") || base.contains("127.0.0.1:3001") {
        return (Some(true), "freellmapi-hub");
    }
    if item["free"].as_bool() == Some(true) || item["is_free"].as_bool() == Some(true) {
        return (Some(true), "provider-metadata");
    }
    if id.ends_with(":free") || id.contains(":free") {
        return (Some(true), "openrouter-free-suffix");
    }
    if let Some(pricing) = item.get("pricing") {
        let zero = |key: &str| {
            pricing
                .get(key)
                .and_then(|value| {
                    value
                        .as_str()
                        .and_then(|text| text.parse::<f64>().ok())
                        .or_else(|| value.as_f64())
                })
                .is_some_and(|value| value == 0.0)
        };
        return (Some(zero("prompt") && zero("completion")), "provider-pricing");
    }
    (None, "no-pricing-metadata")
}

pub(crate) fn model_is_free(provider: &Value, kind: &str, base: &str, item: &Value, id: &str) -> bool {
    model_free_status(provider, kind, base, item, id).0 == Some(true)
}

/// Verifies a provider without saving anything. The UI can test the key the
/// owner just typed, so an invalid token is reported immediately instead of
/// silently failing later during a room conversation.
pub async fn test_provider(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    // `new` (or any unsaved id) tests the draft in the dialog. Stored
    // providers are tested against their saved record plus the typed fields.
    let mut provider = state
        .store
        .get("provider", &id)
        .unwrap_or_else(|| json!({"id":id,"enabled":true}));
    for field in ["baseUrl", "accountId", "kind", "integration"] {
        if let Some(value) = body.get(field).and_then(Value::as_str) {
            provider[field] = json!(value);
        }
    }
    if provider["kind"]=="cli"{
        let Some(source)=provider["baseUrl"].as_str().and_then(|s|s.strip_prefix("cli://")) else{
            return Json(json!({"ok":false,"message":"CLI 주소 오류"})).into_response();
        };
        let valid=super::cli_oauth::credential_verified(source).await;
        return Json(json!({"ok":valid,"message":if valid{"CLI 계정 인증을 확인했습니다."}else{"CLI 로그인이 필요합니다."}})).into_response();
    }
    let key = match body.get("apiKey") {
        Some(Value::String(value)) if !value.starts_with("••") => value.trim().to_string(),
        None | Some(Value::String(_)) => state.read_secret(&format!("provider:{id}")).unwrap_or_default(),
        _ => return error(StatusCode::BAD_REQUEST,"API 키는 문자열이어야 합니다."),
    };
    let key = key.trim();
    let base = crate::engine::gateway::resolved_base_url(&provider);
    if base.contains("ACCOUNT_ID") || base.contains("{accountId}") {
        if let Some(account) = discover_cloudflare_account(key).await {
            provider["accountId"] = json!(account);
        }
    }
    let kind = provider["kind"].as_str().unwrap_or("openai");
    let key = if kind == "codex" {
        let client=match state.account_http_client(30){
            Ok(client)=>client,
            Err(message)=>return Json(json!({"ok":false,"message":message})).into_response(),
        };
        match codex_oauth::fresh_access(&state, &client, &id, key).await {
            Ok(token) => token,
            Err(message) => return Json(json!({"ok":false,"message":message})).into_response(),
        }
    } else {
        key.to_string()
    };
    let model = body["model"]
        .as_str()
        .filter(|value| !value.is_empty())
        .or_else(|| provider["model"].as_str())
        .unwrap_or("")
        .to_string();
    let tested_model = if kind == "codex" && model.is_empty() {
        codex_model()
    } else {
        model.clone()
    };
    let client=match if kind=="codex" { state.account_http_client(20) }
        else { state.provider_http_client(20) } {
        Ok(client)=>client,
        Err(err)=>return error(StatusCode::INTERNAL_SERVER_ERROR,&err),
    };
    if kind == "codex" {
        // Verify account credentials and model visibility without spending a
        // generation or calling unsupported non-streaming Codex responses.
        let account = provider["accountId"].as_str().unwrap_or("");
        match codex_models_live(&state, &client, &id, account, &key).await {
            Ok(models) => {
                let listed = models.iter().any(|entry|entry["id"].as_str()==Some(tested_model.as_str()));
                return Json(json!({
                    "ok":listed,
                    "status":200,
                    "model":tested_model,
                    "accountId":account,
                    "modelCount":models.len(),
                    "message":if listed {
                        format!("Codex OAuth 인증 성공. 계정에서 {}개 모델을 조회했고 선택된 모델도 목록에 있습니다.",models.len())
                    } else {
                        format!("Codex OAuth 인증 성공. 계정에서 {}개 모델을 조회했지만 설정된 모델 '{}'은 목록에 없습니다. 계정 모델을 다시 선택하세요.",models.len(),tested_model)
                    }
                })).into_response();
            }
            Err(message) => return Json(json!({
                "ok":false,
                "message":format!("Codex OAuth 모델 조회 실패: {message}"),
                "model":tested_model
            })).into_response(),
        }
    }
    Json(crate::features::providers::probe::check(&state, &provider, &key).await).into_response()
}

/// Decode the account-specific Codex catalog, never manufacture model IDs.
pub(crate) fn parse_codex_models(value: &Value) -> Result<Vec<Value>, String> {
    let rows = value["models"].as_array()
        .or_else(||value["data"].as_array())
        .ok_or("Codex 응답에 models 배열이 없습니다.")?;
    let mut seen = std::collections::HashSet::new();
    let mut models = Vec::new();
    for row in rows {
        if row["hidden"] == true
            || row["show_in_picker"] == false
            || matches!(row["visibility"].as_str(), Some("hide"|"hidden"|"none"))
        { continue; }
        let Some(id) = row["slug"].as_str()
            .or_else(||row["model"].as_str())
            .or_else(||row["id"].as_str())
            .filter(|id|!id.is_empty()) else { continue };
        if !seen.insert(id.to_string()) { continue; }
        let efforts = row["supported_reasoning_levels"].as_array()
            .or_else(||row["supported_reasoning_efforts"].as_array())
            .or_else(||row["supportedReasoningEfforts"].as_array())
            .cloned().unwrap_or_default();
        models.push(json!({
            "id":id,
            "name":row["display_name"].as_str()
                .or_else(||row["displayName"].as_str()).unwrap_or(id),
            "free":null,
            "freeStatus":"unknown",
            "freeSource":"chatgpt-subscription",
            "reasoningEfforts":efforts.iter().filter_map(|value|
                value.as_str().or_else(||value["effort"].as_str()).or_else(||value["reasoningEffort"].as_str())
            ).collect::<Vec<_>>(),
            "defaultReasoningEffort":row["default_reasoning_level"].as_str()
                .or_else(||row["default_reasoning_effort"].as_str())
                .or_else(||row["defaultReasoningEffort"].as_str()),
            "isDefault":row["is_default"].as_bool()
                .or_else(||row["isDefault"].as_bool()).unwrap_or(false),
        }));
    }
    if models.is_empty() {
        return Err("Codex 계정에서 선택 가능한 모델이 반환되지 않았습니다.".into());
    }
    Ok(models)
}

/// The same authenticated /models endpoint used by Codex's model manager.
/// Client version comes from the installed CLI or its cache, not a fake list.
pub(crate) async fn codex_models_live(
    state: &AppState, client: &reqwest::Client,
    provider_id: &str, account: &str, saved_token: &str,
) -> Result<Vec<Value>, String> {
    if account.is_empty() { return Err("Codex 계정 ID가 없습니다.".into()); }
    let access = codex_oauth::fresh_access(state, client, provider_id, saved_token).await?;
    if access.is_empty() { return Err("Codex OAuth 연결 토큰이 없습니다.".into()); }
    // Codex requires client_version. An absent query gives HTTP 400; using
    // only a stale installed CLI's version hides newer account models.
    // Query the full account catalog first with a generic compatibility
    // version, then retry with the installed CLI's version.
    let mut versions = vec!["99.0.0".to_string()];
    let mut version_command=tokio::process::Command::new("codex");
    version_command.arg("--version");
    let cli_version = tokio::time::timeout(Duration::from_secs(3),
        crate::integrations::local_tools::run_command(&mut version_command,Duration::from_secs(3))
    ).await.ok().and_then(Result::ok)
        .and_then(|output|String::from_utf8(output.stdout).ok())
        .and_then(|stdout|stdout.split_whitespace()
            .find(|part|part.chars().next().is_some_and(|c|c.is_ascii_digit()))
            .map(str::to_string));
    let cache_version = codex_home_file("models_cache.json")
        .and_then(|path|read_limited_utf8(path, MAX_CODEX_MODEL_CACHE_BYTES).ok())
        .and_then(|text|serde_json::from_str::<Value>(&text).ok())
        .and_then(|value|value["client_version"].as_str().map(str::to_string));
    if let Some(version) = cli_version.or(cache_version) {
        if !versions.contains(&version) { versions.push(version); }
    }
    versions.push("0.0.0".to_string());
    let mut failure = String::from("Codex 계정 모델을 조회하지 못했습니다.");
    for version in versions {
        let mut url = reqwest::Url::parse("https://chatgpt.com/backend-api/codex/models")
            .map_err(|e|e.to_string())?;
        url.query_pairs_mut().append_pair("client_version", &version);
        let response = match client.get(url)
            .bearer_auth(&access)
            .header("chatgpt-account-id",account)
            .header("originator","codex_cli_rs")
            .header("Accept","application/json")
            .send().await {
                Ok(response) => response,
                Err(e) => {failure = format!("Codex 모델 조회 연결 실패: {e}");break;}
            };
        if matches!(response.status().as_u16(),401|403) {
            return Err(format!("Codex 계정 인증이 거부되었습니다 (HTTP {}). 재로그인하세요.",response.status()));
        }
        if !response.status().is_success() {
            failure = format!("Codex 모델 조회 HTTP {} (client_version={version})",response.status());
            continue;
        }
        let data=crate::integrations::network::read_bounded_json(
            response,8*1024*1024,"Codex model catalog").await
            .map_err(|_|"Codex 모델 응답 JSON 오류")?;
        match parse_codex_models(&data) {
            Ok(models) => return Ok(models),
            Err(message) => failure = message,
        }
    }
    Err(failure)
}

pub async fn provider_models(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let Some(mut provider) = state.store.get("provider", &id) else {
        return error(StatusCode::NOT_FOUND, "제공자를 찾을 수 없습니다.");
    };
    if provider["kind"]=="cli"{
        let Some(source)=provider["baseUrl"].as_str().and_then(|s|s.strip_prefix("cli://")) else{
            return error(StatusCode::BAD_REQUEST,"CLI 제공자 주소 오류");
        };
        return match crate::engine::cli_model::models(source).await{
            Ok(models)=>Json(json!(models)).into_response(),
            Err(message)=>error(StatusCode::BAD_GATEWAY,&message)
        };
    }
    let key = state.read_secret(&format!("provider:{id}")).unwrap_or_default();
    if needs_account_discovery(&provider) {
        if let Some(account) = discover_cloudflare_account(&key).await {
            provider["accountId"] = json!(account);

        }
    }
    let base = crate::engine::gateway::resolved_base_url(&provider);
    let kind = provider.get("kind").and_then(|value| value.as_str()).unwrap_or("openai");
    if kind == "codex" {
        // The owner's actual Codex catalog replaces the historical four-name stub.
        // Subscription models are not metered as ordinary API-key purchases.
        let client=match state.account_http_client(15){
            Ok(client)=>client,
            Err(message)=>return error(StatusCode::BAD_GATEWAY,&message),
        };
        let account = provider["accountId"].as_str().unwrap_or("");
        let cached = state.store.get("codex_model_catalog", &id)
            .filter(|row| row["accountId"].as_str() == Some(account));
        match codex_models_live(&state, &client, &id, account, &key).await {
            Ok(models) => {
                state.store.put("codex_model_catalog", &json!({
                    "id":id,"accountId":account,"models":models,
                    "fetchedAt":chrono::Utc::now().to_rfc3339()
                }));
                return Json(json!(models)).into_response();
            }
            Err(reason) => {
                if let Some(models) = cached.as_ref().and_then(|row| row["models"].as_array()) {
                    return Json(json!(models.iter().map(|model| {
                        let mut item = model.clone();
                        item["catalogStale"] = json!(true);
                        item
                    }).collect::<Vec<_>>())).into_response();
                }
                // A matching Codex CLI account may already have a local catalog.
                // Never expose the models of another logged-in account.
                if codex_auth().ok().and_then(|auth|
                    auth["tokens"]["account_id"].as_str().map(str::to_string)
                ).as_deref() == Some(account) {
                    if let Some(path) = codex_home_file("models_cache.json") {
                        if let Ok(contents) = read_limited_utf8(path, MAX_CODEX_MODEL_CACHE_BYTES) {
                            if let Ok(value) = serde_json::from_str::<Value>(&contents) {
                                if let Ok(mut rows) = parse_codex_models(&value) {
                                    for row in &mut rows {
                                        row["catalogStale"] = json!(true);
                                    }
                                    return Json(json!(rows)).into_response();
                                }
                            }
                        }
                    }
                }
                return error(StatusCode::BAD_GATEWAY,
                    &format!("Codex 계정 모델 목록을 조회하지 못했습니다: {reason}. 계정 재연결 또는 Codex CLI 모델 동기화를 확인하세요."));
            }
        }
    }
    let cloudflare = base.contains("/client/v4/accounts/") && base.contains("/ai/v1");
    let client = match state.provider_http_client(12) {
        Ok(client) => client,
        Err(message) => return error(StatusCode::INTERNAL_SERVER_ERROR, &message),
    };
    let request = match crate::features::providers::probe::catalog_request(&client, &provider, &key) {
        Ok(request) => request,
        Err(message) => return error(StatusCode::BAD_REQUEST, &message),
    };
    match request.send().await {
        Ok(response) if response.status().is_success() => {
            let Ok(value)=crate::integrations::network::read_bounded_json(
                response,8*1024*1024,"Provider model list").await else {
                return error(StatusCode::BAD_GATEWAY, "서버가 모델 목록 JSON을 반환하지 않았습니다. 서버 주소를 확인하세요.");
            };
            let key_name = if kind == "ollama" {
                "models"
            } else if cloudflare {
                "result"
            } else {
                "data"
            };
            let Some(items) = value[key_name].as_array()
                .or_else(|| if provider["integration"] == "opencode-go" { value["models"].as_array() } else { None }) else {
                return error(StatusCode::BAD_GATEWAY, "모델 목록 형식을 확인할 수 없습니다. 서버 주소와 API 방식을 확인하세요.");
            };
            let mut models: Vec<Value> = items.iter().filter_map(|item| {
                let id = if kind == "ollama" || cloudflare {
                    item["name"].as_str().or_else(|| item["id"].as_str())?
                } else {
                    item["id"].as_str()?
                };
                let (free, source) = model_free_status(&provider, kind, &base, item, id);
                Some(json!({
                    "id": id,
                    "name": item["display_name"].as_str().unwrap_or(id),
                    "free": free,
                    "freeStatus": match free {
                        Some(true) => "free",
                        Some(false) => "paid",
                        None => "unknown",
                    },
                    "freeSource": source,
                }))
            }).collect();
            // Z.ai's model endpoint omits the free flash models even though
            // they are callable. Add them so the picker can show free options.
            if base.contains("z.ai") {
                for id in ["glm-4.7-flash", "glm-4.5-flash", "glm-4.6v-flash"] {
                    if let Some(row) = models.iter_mut().find(|row| row["id"] == id) {
                        row["free"] = json!(true);
                        row["freeStatus"] = json!("free");
                        row["freeSource"] = json!("z.ai-free-list");
                    } else {
                        models.push(json!({
                            "id":id,"name":id,"free":true,
                            "freeStatus":"free","freeSource":"z.ai-free-list"
                        }));
                    }
                }
            }
            Json(json!(models)).into_response()
        }
        Ok(response) => {
            let status = response.status();
            // A public models.dev catalog is not a substitute for account
            // authorization, but model names can be inspected without a key.
            if key.is_empty() && !provider["local"].as_bool().unwrap_or(false) {
                if let Ok(metadata) = load_models_dev_document().await {
                    if let Some(models) = public_models_for_endpoint(&metadata, &base) {
                        return Json(json!(models)).into_response();
                    }
                }
            }
            let hint = match status.as_u16() {
                401 | 403 => "API 키와 모델 조회 권한을 확인하세요.",
                404 | 405 => "서버 주소를 확인하세요. 모델 목록을 제공하지 않는 API는 모델 ID를 직접 입력할 수 있습니다.",
                _ => "잠시 후 다시 조회하거나 API 서비스 상태를 확인하세요.",
            };
            error(StatusCode::BAD_GATEWAY, &format!("모델 목록 조회 실패 (HTTP {status}). {hint}"))
        }
        Err(err) => {
            if key.is_empty() && !provider["local"].as_bool().unwrap_or(false) {
                if let Ok(metadata) = load_models_dev_document().await {
                    if let Some(models) = public_models_for_endpoint(&metadata, &base) {
                        return Json(json!(models)).into_response();
                    }
                }
            }
            error(StatusCode::BAD_GATEWAY, &err.to_string())
        },
    }
}
