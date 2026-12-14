//! Conversational setup HTTP handler: settings are done by talking,
//! not by hunting through panels. Parsing lives in setup_parse,
//! background-status wording in setup_work_status; this file only
//! executes a parsed command against the store and answers.

#[path = "setup_parse.rs"]
pub(crate) mod parse;
#[path = "setup_work_status.rs"]
pub(crate) mod work_status;
#[path = "setup_assistants.rs"]
pub(crate) mod assistants;
#[path = "setup_ranks.rs"]
pub(crate) mod ranks;

use parse::{
    choose_engine, default_model, find_agent, installed_match, known_service, model_pack,
    pick_download_option, pick_verified_candidate, slug_from_origin, SetupCommand,
};
use work_status::work_status_message;
use crate::state::AppState;
use axum::{extract::State, response::{IntoResponse, Response}, Json};
use serde_json::{json, Value};

/// "검증 통과한 모델 연결해줘" end to end: installed candidate is
/// loaded (health-checked provider registration happens in load),
/// a missing one is downloaded with autoLoad so completion starts
/// it. Registering a provider record for a model that is not
/// running is a fake connect and is never done here.
async fn connect_verified(state: &AppState) -> Result<Value, String> {
    let trends = state.store.all(super::market::TREND_HUB_KIND);
    let runs = state.store.all(crate::kinds::product::GOLDEN_RUN);
    let Some((title, model)) = pick_verified_candidate(&trends, &runs) else {
        return Ok(json!({"handled": true, "kind": "connect_verified_model",
            "connected": false,
            "message": "아직 자체 검증을 통과한 증류 모델이 없어. 허브에서 최신 증류 모델을 계속 보고, 검증 통과하면 그때 연결할게. 검증 안 된 모델은 추천도 연결도 안 해."}));
    };
    let installed = crate::addons::models::installed(state);
    if let Some(item) = installed_match(&installed, &title, &model) {
        let id = item["id"].as_str().unwrap_or_default().to_string();
        let _change = crate::addons::models::RUNTIME_CHANGE.lock().await;
        crate::addons::models::load(state, &id, None).await?;
        state.store.audit("model.verified_connected", json!({"title": title}));
        return Ok(json!({"handled": true, "kind": "connect_verified_model",
            "connected": true, "ready": true, "model": model,
            "message": format!("자체 검증 통과한 '{title}' 켰어. 이제 바로 대화하면 돼.")}));
    }
    // Not on disk yet: resolve a real downloadable option that fits
    // this machine, then download with autoLoad. No fitting option
    // or an unreachable hub is reported, not papered over.
    let hardware = crate::engine::stage_hij::detect_hardware(state);
    let details = crate::addons::models::details(&title).await
        .map_err(|error| format!("검증 통과한 '{title}' 다운로드 정보를 못 가져왔어: {error}"))?;
    let options = details["options"].as_array().cloned().unwrap_or_default();
    let Some(option) = pick_download_option(
        &options, hardware.fast_budget_bytes(), hardware.disk_free_bytes,
    ) else {
        return Ok(json!({"handled": true, "kind": "connect_verified_model",
            "connected": false,
            "message": format!("자체 검증 통과한 '{title}'가 이 기계 메모리나 저장 공간에 맞는 크기로 없어. 연결한 척하지 않을게 — 더 작은 검증 모델이 나오면 그때 연결할게.")}));
    };
    let option_id = option["id"].as_str().unwrap_or_default().to_string();
    let format = option["format"].as_str().unwrap_or("gguf").to_string();
    let files: Vec<String> = option["files"].as_array().into_iter().flatten()
        .filter_map(|file| file.as_str().map(str::to_string)
            .or_else(|| file["path"].as_str().map(str::to_string)))
        .collect();
    let revision = details["revision"].as_str();
    let job = crate::addons::models::start_download_at_revision(
        state.clone(), title.clone(), option_id, format, files, revision)?;
    let job_id = job["id"].as_str().unwrap_or_default().to_string();
    // Completion starts the model (download worker autoLoad); if the
    // job already finished before the flag landed, load right here.
    state.store.patch_records(crate::kinds::job::MODEL_JOB, &[job_id.clone()],
        &json!({"autoLoad": true}));
    let current = state.store.get(crate::kinds::job::MODEL_JOB, &job_id)
        .unwrap_or(job);
    if current["status"].as_str() == Some("completed") {
        if let Some(installed_id) = current["installedId"].as_str() {
            let _change = crate::addons::models::RUNTIME_CHANGE.lock().await;
            crate::addons::models::load(state, installed_id, None).await?;
            state.store.audit("model.verified_connected", json!({"title": title}));
            return Ok(json!({"handled": true, "kind": "connect_verified_model",
                "connected": true, "ready": true, "model": model,
                "message": format!("자체 검증 통과한 '{title}' 켰어. 이제 바로 대화하면 돼.")}));
        }
    }
    state.store.audit("model.verified_download_started", json!({"title": title}));
    Ok(json!({"handled": true, "kind": "connect_verified_model",
        "connected": false, "downloading": true, "jobId": job_id, "model": model,
        "message": format!("자체 검증 통과한 '{title}' 다운로드를 시작했어. 다 받으면 자동으로 켜서 바로 대화할 수 있게 할게. 진행 상황은 '작업 상황 알려줘'라고 물어봐.")}))
}

pub async fn command(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let text = body["text"].as_str().unwrap_or("");
    let Some(cmd) = parse::parse(text) else {
        return Json(json!({"handled": false})).into_response();
    };
    if let SetupCommand::RefreshAssistantHub { url } = &cmd {
        let url = url.clone()
            .or_else(|| std::env::var("DOMINION_ASSISTANT_HUB_URL").ok())
            .filter(|u| !u.trim().is_empty());
        let Some(url) = url else {
            return Json(json!({"handled": true, "kind": "assistant_hub_refresh",
                "message": "갱신할 허브 주소가 아직 없어. '비서 목록 갱신해줘 https://…/assistants.json'처럼 주소를 말해주면 그 문서로 목록을 갈아끼울게. 지금 목록은 내장 시드야."})).into_response();
        };
        return match assistants::refresh_from_hub(&state, &url).await {
            Ok((upserted, removed)) => Json(json!({"handled": true,
                "kind": "assistant_hub_refresh", "upserted": upserted, "removed": removed,
                "message": format!("비서 목록 갱신했어. {upserted}곳 반영, {removed}곳 제거.")})).into_response(),
            Err(e) => Json(json!({"handled": true, "error": e})).into_response(),
        };
    }
    if cmd == SetupCommand::ConnectVerifiedModel {
        return match connect_verified(&state).await {
            Ok(v) => Json(v).into_response(),
            Err(e) => Json(json!({"handled": true, "error": e})).into_response(),
        };
    }
    let result: Result<Value, String> = (|| {
        match cmd {
            SetupCommand::CreateRoom { name } => {
                // Same validation as the manual room form: active
                // agents only, 1..=32 participants, no duplicate room.
                if state.store.all(crate::kinds::room::ROOM).iter()
                    .any(|room| room["name"].as_str() == Some(name.as_str()))
                {
                    return Err(format!("'{name}' 그룹방이 이미 있어."));
                }
                let agent_ids: Vec<Value> = state.store.all(crate::kinds::agent::AGENT)
                    .iter()
                    .filter(|a| a["enabled"] != false)
                    .filter_map(|a| a["id"].as_str().map(|id| json!(id)))
                    .take(32)
                    .collect();
                if agent_ids.is_empty() {
                    return Err("그룹방에 넣을 에이전트가 없어. 먼저 에이전트부터 만들어줘.".into());
                }
                let room = state.store.put(crate::kinds::room::ROOM, &json!({
                    "name": name, "agentIds": agent_ids, "routingMode": "discussion",
                    "rounds": 1, "maxTurns": 6, "toolsEnabled": true, "autoLearning": true,
                })).ok_or("그룹방을 만들 수 없습니다.")?;
                state.bus.record(crate::kinds::room::ROOM, &room);
                Ok(json!({"handled": true, "kind": "room", "room": room,
                          "message": format!("그룹방 '{name}' 만들었어. 에이전트 {}명 들어갔어.", agent_ids.len())}))
            }
            SetupCommand::CreateAgent { name, role } => {
                let (provider_id, model) = default_model(&state);
                let persona = role.as_deref().map(|r| format!("너는 {name}이다. 역할: {r}.\n{}", ranks::EXECUTOR_PERSONA))
                    .unwrap_or_else(|| format!("너는 {name}이다.\n{}", ranks::EXECUTOR_PERSONA));
                let mut record = json!({"name": name, "systemPrompt": persona, "enabled": true});
                ranks::stamp(&mut record, ranks::EXECUTOR);
                if let Some(p) = provider_id { record["providerId"] = json!(p); }
                if let Some(m) = model { record["model"] = json!(m); }
                let agent = state.store.put(crate::kinds::agent::AGENT, &record)
                    .ok_or("에이전트를 만들 수 없습니다.")?;
                state.bus.record(crate::kinds::agent::AGENT, &agent);
                let message = match (&record["providerId"], &record["model"]) {
                    (Value::String(_), Value::String(model)) =>
                        format!("에이전트 '{name}' 만들었어. 모델 {model} 붙였어, 바로 일할 수 있어."),
                    _ => format!("에이전트 '{name}' 만들었어. 아직 모델이 안 붙었어 — 모델·연결에서 하나 연결하면 바로 일해."),
                };
                Ok(json!({"handled": true, "kind": "agent", "agent": agent,
                          "message": message}))
            }
            SetupCommand::RenameAgent { from, to } => {
                let agent = find_agent(&state, &from).ok_or_else(|| format!("'{from}' 에이전트를 못 찾았어."))?;
                let id = agent["id"].as_str().unwrap_or("").to_string();
                let saved = state.store.patch_records(crate::kinds::agent::AGENT, &[id], &json!({"name": to}))
                    .and_then(|mut v| v.pop()).ok_or("이름을 바꿀 수 없습니다.")?;
                state.bus.record(crate::kinds::agent::AGENT, &saved);
                Ok(json!({"handled": true, "kind": "rename", "agent": saved,
                          "message": format!("이름을 '{to}'로 바꿨어.")}))
            }
            SetupCommand::SetPersona { agent: name, persona } => {
                let agent = find_agent(&state, &name).ok_or_else(|| format!("'{name}' 에이전트를 못 찾았어."))?;
                let id = agent["id"].as_str().unwrap_or("").to_string();
                let prompt = format!("너는 {name}이다. {persona}. 사용자의 지시를 수행하고 결과를 간결하게 보고한다.");
                let saved = state.store.patch_records(crate::kinds::agent::AGENT, &[id], &json!({"systemPrompt": prompt}))
                    .and_then(|mut v| v.pop()).ok_or("페르소나를 바꿀 수 없습니다.")?;
                state.bus.record(crate::kinds::agent::AGENT, &saved);
                Ok(json!({"handled": true, "kind": "persona", "agent": saved,
                          "message": format!("'{name}' 페르소나 바꿨어.")}))
            }
            SetupCommand::CreateSessionProfile { id, origin } => {
                let profile = crate::engine::session_profiles::create(
                    &state.config.data_dir, &id, &id, &origin)?;
                Ok(json!({"handled": true, "kind": "session_profile", "profile": profile,
                          "message": format!("세션 '{id}' 만들었어. 한 번 로그인하면 그다음부터 에이전트가 그 세션으로 일해.")}))
            }
            SetupCommand::RecommendModelPack => {
                let hardware = crate::engine::stage_hij::detect_hardware(&state);
                let (pack, fit, next) = model_pack(hardware.fast_budget_bytes(), hardware.disk_free_bytes);
                let engine = choose_engine(&hardware, pack);
                let engine_ko = engine.map(|e| format!(" 실행기는 {e}로 골랐어."))
                    .unwrap_or_default();
                Ok(json!({"handled": true, "kind": "model_pack",
                          "pack": pack, "fitKo": fit, "nextKo": next,
                          "engine": engine,
                          "action": {"kind": "connect_verified_model",
                                     "command": "검증 통과한 모델 연결해줘"},
                          "hardware": crate::engine::stage_hij::hardware_json(&hardware),
                          "message": format!("'{pack}' 팩이 맞아. {fit}.{engine_ko} {next}. 숫자 설정은 없어 — '검증 통과한 모델 연결해줘'라고 말하면 다운로드부터 켜기까지 이어서 할게.")}))
            }
            // Handled asynchronously above (download/load await).
            SetupCommand::ConnectVerifiedModel => {
                Err("검증 모델 연결을 처리할 수 없습니다.".into())
            }
            SetupCommand::WorkStatus => {
                // Bounded overview, never a decode of all job history:
                // asking must stay instant however long the user has
                // been running this. Approvals ride the status index.
                let jobs = state.store.job_dashboard_overview(32).unwrap_or_default();
                let approvals = state.store.outstanding_approvals().unwrap_or_default();
                Ok(json!({"handled": true, "kind": "work_status",
                          "message": work_status_message(&jobs, &approvals)}))
            }
            SetupCommand::RefuseSecretInChat => {
                Ok(json!({"handled": true, "kind": "secret_refused",
                    "message": "비밀번호는 채팅에 적지 마. 저장도 안 했어. 연결할 때 뜨는 로그인 창에서 네가 한 번만 로그인하면, 그다음부터 에이전트가 그 세션으로 일해. 비밀은 모델이 못 봐."}))
            }
            SetupCommand::ConnectService { label, origin } => {
                let Some(origin) = origin else {
                    return Ok(json!({"handled": true, "kind": "connect_ask_address",
                        "message": format!("'{label}' 주소만 알려줘. 예: https://example.com 연결해줘. 목록에 없어도 돼. 주소 받으면 로그인 창 띄울게 — 인증은 네가 한 번, 그다음은 에이전트가 세션으로 일해.")}));
                };
                let id = known_service(&label).map(|(id, _)| id.to_string())
                    .unwrap_or_else(|| slug_from_origin(&origin));
                // Already connected: report state honestly, no duplicate.
                if let Some(existing) = crate::engine::session_profiles::get(&state.config.data_dir, &id) {
                    let state_ko = match existing.state {
                        crate::engine::session_profiles::ProfileState::Active => "연결돼 있어. 에이전트가 바로 일할 수 있어",
                        crate::engine::session_profiles::ProfileState::NeedsLogin => "연결 준비됐어. 로그인 창에서 한 번만 로그인해줘",
                        crate::engine::session_profiles::ProfileState::HandoffWaiting => "인증 확인을 기다리는 중이야. 창에서 인증만 마쳐줘",
                        crate::engine::session_profiles::ProfileState::Expired => "세션이 만료됐어. 다시 한 번 로그인해줘",
                        crate::engine::session_profiles::ProfileState::Blocked => "사이트가 자동 접속을 막았어. 같은 방식으로는 안 돼서 멈춘 상태야",
                    };
                    return Ok(json!({"handled": true, "kind": "connect_service",
                        "profile": existing, "message": format!("'{label}' {state_ko}.")}));
                }
                let profile = crate::engine::session_profiles::create(
                    &state.config.data_dir, &id, &label, &origin)?;
                Ok(json!({"handled": true, "kind": "connect_service", "profile": profile,
                    "message": format!("'{label}' 연결 준비됐어. 로그인 창에서 네가 한 번만 로그인하면 돼. 비밀번호는 채팅에 적지 말고 창에 직접 넣어 — 모델은 못 봐. 그다음부터 에이전트가 그 세션으로 일해. 사이트가 자동 접속을 막으면 막힌다고 그대로 알려줄게.")}))
            }
            SetupCommand::SummonAssistants => {
                let entries = assistants::registry(&state);
                let mut picked = assistants::mentioned(&entries, text);
                if picked.is_empty() {
                    // Unlisted service by address: register it into
                    // the same registry, then summon it.
                    if let Some(url) = text.split_whitespace()
                        .find(|w| w.starts_with("https://"))
                    {
                        let origin = url.trim_end_matches(|c| matches!(c, ',' | '.' | '。'));
                        let label = parse::after(text, &["이름은 ", "이름 "])
                            .unwrap_or_else(|| parse::slug_from_origin(origin));
                        picked = vec![assistants::register_unknown(&state, &label, origin)];
                    }
                }
                if picked.is_empty() {
                    let names: Vec<&str> = entries.iter().take(12)
                        .map(|e| e.name.as_str()).collect();
                    return Ok(json!({"handled": true, "kind": "summon_assistants",
                        "message": format!("부를 비서를 못 찾았어. 지금 목록에 {}곳 있어 — 예: {}. 목록에 없는 서비스는 주소랑 같이 말해줘. 예: https://example.com 그룹방에 넣어줘 이름은 새비서",
                            entries.len(), names.join(", "))}));
                }
                assistants::summon(&state, &picked, "AI 비서 그룹방")
            }
            SetupCommand::RefreshAssistantHub { .. } => {
                Err("비서 목록 갱신을 처리할 수 없습니다.".into())
            }
            SetupCommand::SetAvatar { agent: name } => {
                let agent = find_agent(&state, &name).ok_or_else(|| format!("'{name}' 에이전트를 못 찾았어."))?;
                let attachment_id = body["attachmentIds"].as_array()
                    .and_then(|a| a.first()).and_then(|v| v.as_str())
                    .ok_or("이미지를 채팅창에 붙여넣고 다시 말해줘.")?;
                let (file, bytes) = crate::engine::attachments::read(&state, attachment_id)?;
                if file["isImage"] != true { return Err("이미지 파일이 아니야.".into()); }
                let ext = match file["mimeType"].as_str().unwrap_or("") {
                    "image/png" => "png", "image/jpeg" => "jpg", "image/webp" => "webp",
                    _ => return Err("PNG/JPEG/WebP 이미지만 아바타로 쓸 수 있어.".into()),
                };
                let id = agent["id"].as_str().unwrap_or("").to_string();
                let filename = crate::engine::personas::save_avatar_public(&state, &id, &bytes, ext)?;
                let saved = state.store.patch_records(crate::kinds::agent::AGENT, &[id.clone()],
                    &json!({"avatarUrl": format!("/api/agents/{id}/avatar?v={filename}"), "avatarFile": filename, "avatar": Value::Null}))
                    .and_then(|mut v| v.pop()).ok_or("아바타를 적용할 수 없습니다.")?;
                state.bus.record(crate::kinds::agent::AGENT, &saved);
                Ok(json!({"handled": true, "kind": "avatar", "agent": saved,
                          "message": format!("'{name}' 아이콘 적용했어.")}))
            }
        }
    })();
    match result {
        Ok(v) => Json(v).into_response(),
        Err(e) => Json(json!({"handled": true, "error": e})).into_response(),
    }
}

/// Fast-search providers the user can connect with one button. Keys are
/// write-only: sealed into the vault on connect, never returned by any
/// read (status is a boolean), never shown to the model. The tool layer
/// unseals at call time and injects into the provider request only.
const SEARCH_PROVIDERS: [(&str, &str); 3] = [
    ("perplexity", "Perplexity"),
    ("exa", "Exa"),
    ("brave", "Brave"),
];

fn search_status(state: &AppState) -> Value {
    json!({
        "providers": SEARCH_PROVIDERS.iter().map(|(id, label)| json!({
            "id": id, "label": label,
            "connected": state.store.has_secret(&format!("search:{id}")),
        })).collect::<Vec<_>>(),
        "message": "연결 안 해도 무료 검색으로 바로 돼요. 연결하면 더 빠른 검색을 같이 써요.",
    })
}

pub async fn search_connect_status(State(state): State<AppState>) -> Response {
    Json(search_status(&state)).into_response()
}

pub async fn search_connect(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let provider = body["provider"].as_str().unwrap_or("");
    let key = body["key"].as_str().unwrap_or("").trim();
    if !SEARCH_PROVIDERS.iter().any(|(id, _)| *id == provider) {
        return Json(json!({"error": "지원하지 않는 검색 연결입니다."})).into_response();
    }
    if key.is_empty() || key.chars().count() > 512 {
        return Json(json!({"error": "연결 키를 확인해 주세요."})).into_response();
    }
    state.save_secret(&format!("search:{provider}"), key);
    state.store.audit("search.connected", json!({"provider": provider}));
    Json(search_status(&state)).into_response()
}

pub async fn search_disconnect(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let provider = body["provider"].as_str().unwrap_or("");
    if !SEARCH_PROVIDERS.iter().any(|(id, _)| *id == provider) {
        return Json(json!({"error": "지원하지 않는 검색 연결입니다."})).into_response();
    }
    state.store.remove_secret(&format!("search:{provider}"));
    state.store.audit("search.disconnected", json!({"provider": provider}));
    Json(search_status(&state)).into_response()
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
