//! Team launch, stop/remove/reset lifecycle and the room state snapshot.
use super::{bad, conflict, failed, lock, response, room, submit, ApiResult};
use crate::engine::{memory, rooms};
use crate::state::AppState;
use axum::{Json, extract::{Path, State}, http::StatusCode, response::Response};
use serde_json::{json, Value};
use std::collections::HashSet;

/// The owner explicitly launches native Team execution for this room.
/// Persist an idempotent request BEFORE doing any potentially paid planning.
pub async fn team_launch(
    State(state):State<AppState>,Path(id):Path<String>,Json(body):Json<Value>
)->Response{
    response((||{
        let goal=body["goal"].as_str().map(str::trim).filter(|s|!s.is_empty()&&s.len()<=4000)
            .ok_or_else(||bad("Team 목표는 1~4000바이트여야 합니다."))?;
        let nonce=body["clientRequestId"].as_str()
            .filter(|s|uuid::Uuid::parse_str(s).is_ok())
            .ok_or_else(||bad("Team 요청 ID가 올바르지 않습니다."))?;
        let parallel=body["maxParallel"].as_u64().unwrap_or(3);
        if !(1..=4).contains(&parallel) {return Err(bad("동시 Worker는 1~4명입니다."));}
        if !body.is_object()||body.as_object().is_some_and(|o|
            o.keys().any(|k|!matches!(k.as_str(),"goal"|"clientRequestId"|"maxParallel"))) {
            return Err(bad("Team 목표와 실행 설정만 지정할 수 있습니다."));
        }
        let _guard=lock(&state,&id)?;
        let config=room(&state,&id)?;
        let session=rooms::ensure_room_session(&state,&id).map_err(bad)?;
        let session_id=session["id"].as_str().ok_or_else(||failed("그룹 세션이 없습니다."))?;
        let launch_id=format!("room-team-launch:{}",memory::stable_id(&[&id,nonce]));
        if let Some(previous)=state.store.get(crate::kinds::room::ROOM_TEAM_LAUNCH,&launch_id) {
            if previous[crate::fields::identity::ROOM_ID]!=id||previous[crate::fields::identity::SESSION_ID]!=session_id
                ||previous["goal"]!=goal||previous["maxParallel"]!=parallel{
                return Err(conflict("같은 Team 요청 ID로 다른 작업을 시작할 수 없습니다."));
            }
            return Ok(previous);
        }
        if config["toolsEnabled"]!=true||session["readOnly"]==true
            ||session["toolsEnabled"]==false||session["toolsExecutionEnabled"]==false{
            return Err((StatusCode::FORBIDDEN,"그룹 도구 사용 권한을 먼저 켜세요.".into()));
        }
        if state.is_cancelled(session_id){
            return Err(conflict("중단된 그룹 세션입니다. 세션 상태를 확인하세요."));
        }
        let launch=json!({"id":launch_id,"roomId":id,"sessionId":session_id,
            "status":"planning","goal":goal,"maxParallel":parallel,
            "createdAt":chrono::Utc::now().to_rfc3339(),
            "clientRequestId":nonce,"jobId":null,"error":null});
        let saved=match state.store.put_if_absent(crate::kinds::room::ROOM_TEAM_LAUNCH,&launch){
            Some(saved)=>saved,
            None=>return state.store.get(crate::kinds::room::ROOM_TEAM_LAUNCH,&launch_id)
                .filter(|old|old[crate::fields::identity::ROOM_ID]==id&&old[crate::fields::identity::SESSION_ID]==session_id
                    &&old["goal"]==goal&&old["maxParallel"]==parallel)
                .ok_or_else(||conflict("요청 ID가 이미 사용됐거나 예약 상태가 불확실합니다.")),
        };
        state.bus.record(crate::kinds::room::ROOM_TEAM_LAUNCH,&saved);
        let task_state=state.clone();
        let launch_ref=launch_id.clone();
        let session_ref=session_id.to_string();
        let args=json!({"goal":goal,"maxParallel":parallel});
        let workspace=session["workspaceDir"].as_str().filter(|s|!s.is_empty())
            .map(std::path::PathBuf::from).unwrap_or_else(||state.config.workspace.clone());
        let session_snapshot=session.clone();
        let room_ref=id.clone();
        tokio::spawn(async move{
            let result:Result<Value,String>=async{
                // Native Room turns already hold room-run while speaking.
                // This owner action must never replace their active budget.
                let room_lock=format!("room-run:{room_ref}");
                if !task_state.begin_session(&room_lock){
                    return Err("그룹 대화가 진행 중입니다. 완료 후 Team을 실행하세요.".into());
                }
                let _room_guard=task_state.session_guard(&room_lock);
                if !task_state.begin_session(&session_ref){
                    return Err("그룹 세션에서 다른 실행이 진행 중입니다.".into());
                }
                let _session_guard=task_state.session_guard(&session_ref);
                let latest=task_state.store.get(crate::kinds::room::ROOM,&room_ref)
                    .ok_or("그룹방이 삭제되었습니다.")?;
                if latest["toolsEnabled"]!=true||task_state.is_cancelled(&session_ref){
                    return Err("그룹 도구 권한이 꺼졌거나 실행이 중단되었습니다.".into());
                }
                let execution=json!({"id":launch_ref,"kind":"team_launch",
                    "sessionId":session_ref,"roomId":room_ref,"status":"running",
                    "startedAt":chrono::Utc::now().to_rfc3339()});
                let document=task_state.store.put_if_absent(crate::kinds::execution::EXECUTION,&execution)
                    .ok_or("Team 실행 기록을 예약하지 못했습니다.")?;
                task_state.bus.record(crate::kinds::execution::EXECUTION,&document);
                // team_execute needs an ACTIVE parent budget binding.
                // Using a separate tool call without this guard only displays
                // UI and then fails at enqueue_team.
                // The room's tokenBudget must bound the Team tree too, otherwise
                // begin() falls back to the 64k default and workers are rejected
                // before any model call.
                let launch_session=crate::engine::execution_budget::with_room_token_budget(
                    &session_snapshot,&latest);
                let budget=crate::engine::execution_budget::begin(
                    &task_state,&launch_session,&launch_ref)?;
                let ctx=crate::engine::tools::ToolContext{
                    workspace:&workspace,store:&task_state.store,state:&task_state,
                    session_id:&session_ref,agent_id:None,
                    tools_enabled:true,tools_execution_enabled:true,
                };
                let mut args=args;
                args["wait"]=json!(false); // The UI tracks queued jobs asynchronously.
                let outcome=crate::engine::tools::execute(
                    &ctx,"team_execute",&args,&launch_ref).await;
                drop(budget);
                let patch=json!({"status":if outcome.is_ok(){"completed"}else{"failed"},
                    "finishedAt":chrono::Utc::now().to_rfc3339()});
                if let Some(updated)=task_state.store.patch_if(crate::kinds::execution::EXECUTION,&launch_ref,
                    "status",&json!("running"),&patch){
                    task_state.bus.record(crate::kinds::execution::EXECUTION,&updated);
                }
                outcome
            }.await;
            let (status,patch)=match result{
                Ok(info)=>("queued",json!({"status":"queued","jobId":info[crate::fields::identity::JOB_ID],
                    "steps":info["steps"],"finishedPlanningAt":chrono::Utc::now().to_rfc3339()})),
                Err(error)=>("failed",json!({"status":"failed","error":error,
                    "finishedPlanningAt":chrono::Utc::now().to_rfc3339()})),
            };
            if let Some(updated)=task_state.store.patch_if(crate::kinds::room::ROOM_TEAM_LAUNCH,&launch_ref,
                "status",&json!("planning"),&patch){
                task_state.bus.record(crate::kinds::room::ROOM_TEAM_LAUNCH,&updated);
                task_state.store.audit("room.team_launch_settled",
                    json!({"roomId":updated[crate::fields::identity::ROOM_ID],"launchId":launch_ref,
                        "jobId":updated[crate::fields::identity::JOB_ID],"status":status}));
            }else{
                task_state.store.audit("room.team_launch_settle_failed",
                    json!({"launchId":launch_ref,"status":status}));
            }
        });
        Ok(saved)
    })())
}
/// Read only the launch receipt bound to this room; never another group's job.
pub async fn team_launch_status(
    State(state):State<AppState>,Path((id,launch_id)):Path<(String,String)>
)->Response{
    response((||{
        let config=room(&state,&id)?;
        let session_id=config[crate::fields::identity::SESSION_ID].as_str().ok_or_else(||failed("그룹 세션이 없습니다."))?;
        let mut row=state.store.get(crate::kinds::room::ROOM_TEAM_LAUNCH,&launch_id)
            .filter(|v|v[crate::fields::identity::ROOM_ID]==id&&v[crate::fields::identity::SESSION_ID]==session_id)
            .ok_or((StatusCode::NOT_FOUND,"이 그룹의 Team 실행을 찾을 수 없습니다.".into()))?;
        // A process restart can interrupt a paid planning call. Never
        // automatically replay it or leave the UI spinning indefinitely.
        // This is an observation only: a delayed settlement can still win.
        if row["status"]=="planning"&&row["createdAt"].as_str()
            .and_then(|s|chrono::DateTime::parse_from_rfc3339(s).ok())
            .is_some_and(|at|chrono::Utc::now().signed_duration_since(at)
                >chrono::Duration::minutes(15)) {
            row["status"]=json!("uncertain");
            row["error"]=json!("계획 생성이 중단되었거나 오래 걸렸습니다. 이전 호출의 정산 상태를 확인하세요.");
        }
        Ok(row)
    })())
}

/// The historical /run endpoint uses exactly the same persisted owner flow.
pub async fn run(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    response(submit(&state, &id, &body))
}

pub(crate) fn stop_room(state: &AppState, id: &str) -> ApiResult {
    let _guard = lock(state, id)?;
    stop_room_locked(state, id)
}
fn stop_room_locked(state: &AppState, id: &str) -> ApiResult {
    let config = room(state, id)?;
    let session_id = config[crate::fields::identity::SESSION_ID].as_str();
    let pending = state
        .store
        .all(crate::kinds::job::JOB)
        .into_iter()
        .filter(|job| {
            job["kind"] == "room"
                && job["input"][crate::fields::identity::ROOM_ID] == id
                && matches!(job["status"].as_str(), Some("queued" | "running"))
        })
        .collect::<Vec<_>>();
    if let Some(session_id) = session_id {
        state.cancel_session(session_id);
    }
    // Old imported jobs may lack a session binding until their first turn.
    for job in &pending {
        if let Some(job_id) = job["id"].as_str() {
            if let Some(saved)=state.store.patch_if(crate::kinds::job::JOB,job_id,"cancelRequested",job.get("cancelRequested").unwrap_or(&Value::Null),
                &json!({"cancelRequested":true,"status":"cancelled","finishedAt":chrono::Utc::now().to_rfc3339()})){state.bus.record(crate::kinds::job::JOB,&saved);}
        }
    }
    if let Some(saved) = state.store.patch_if(crate::kinds::room::ROOM,
        id,
        "id",
        &json!(id),
        &json!({"stoppedAt":chrono::Utc::now().to_rfc3339()}),
    ) {
        state.bus.record(crate::kinds::room::ROOM, &saved);
    }
    Ok(
        json!({"ok":true,"roomId":id,"sessionId":session_id,"status":"stopped","cancelledJobs":pending.len()}),
    )
}
pub async fn stop(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    response(stop_room(&state, &id))
}
pub async fn remove(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    response((|| {
        let _guard = lock(&state, &id)?;
        stop_room_locked(&state, &id)?;
        if !state.store.remove(crate::kinds::room::ROOM, &id) {
            return Err(failed("회의실을 삭제할 수 없습니다."));
        }
        state
            .bus
            .emit(json!({"type":"record","kind":"room","removed":id}));
        // Keep the transcript as a durable archive; never erase owner messages.
        Ok(json!({"ok":true}))
    })())
}

/// Archives the current room transcript and binds the room to a fresh empty
/// session. The room, members, settings and knowledge stay intact; the old
/// session and all of its messages remain available as a durable archive.
pub async fn reset(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    response((|| {
        let _guard = lock(&state, &id)?;
        stop_room_locked(&state, &id)?;
        let current = rooms::ensure_room_session(&state, &id).map_err(bad)?;
        let previous_session_id = current["id"]
            .as_str()
            .ok_or_else(|| failed("회의실 세션 ID가 없습니다."))?
            .to_string();
        crate::engine::chat::close_session_approvals(&state, &previous_session_id);

        let current_room = room(&state, &id)?;
        let title = current_room
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("대화방");
        let session_id = format!("room:{id}:{}", uuid::Uuid::new_v4().simple());
        let record = json!({
            "id": session_id,
            "title": title,
            "roomId": id,
            "kind": "room",
            "createdAt": chrono::Utc::now().to_rfc3339(),
        });
        if state.store.put_if_absent(crate::kinds::session::SESSION, &record).is_none() {
            return Err(failed("새 대화방 세션을 만들 수 없습니다."));
        }
        let binding = current_room.get(crate::fields::identity::SESSION_ID).unwrap_or(&Value::Null);
        let Some(saved) = state.store.patch_if(crate::kinds::room::ROOM,
            &id,
            "sessionId",
            binding,
            &json!({
                "sessionId": session_id,
                "status": "idle",
                "pauseReason": Value::Null,
                "activeAgentId": Value::Null,
                "resetAt": chrono::Utc::now().to_rfc3339(),
            }),
        ) else {
            return Err(conflict("대화방 세션이 동시에 변경되었습니다. 다시 시도하세요."));
        };
        state.bus.record(crate::kinds::room::ROOM, &saved);
        crate::engine::room_state::clear(&state, &id);
        Ok(json!({
            "ok": true,
            "roomId": id,
            "previousSessionId": previous_session_id,
            "sessionId": session_id,
        }))
    })())
}

pub async fn state(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    response((|| {
        let config = room(&state, &id)?;
        let session = rooms::ensure_room_session(&state, &id).map_err(bad)?;
        let session_id = session["id"]
            .as_str()
            .ok_or_else(|| failed("회의실 세션 ID가 없습니다."))?;
        let mut jobs = state
            .store
            .all(crate::kinds::job::JOB)
            .into_iter()
            .filter(|job| job["kind"] == "room" && job["input"][crate::fields::identity::ROOM_ID] == id)
            .collect::<Vec<_>>();
        jobs.sort_by(|a, b| {
            b["queuedAt"]
                .as_str()
                .unwrap_or("")
                .cmp(a["queuedAt"].as_str().unwrap_or(""))
        });
        let queue_depth = jobs.iter().filter(|job| job["status"] == "queued").count();
        let running = jobs.iter().find(|job| job["status"] == "running");
        let active_agent = running
            .and_then(|job| job["roomState"]["activeAgentId"].as_str())
            .or_else(|| {
                if running.is_some() {
                    config["activeAgentId"].as_str()
                } else {
                    None
                }
            });
        let status = if running.is_some() {
            "running"
        } else if queue_depth > 0 {
            "queued"
        } else if !config["stoppedAt"].is_null() {
            "stopped"
        } else if matches!(config["status"].as_str(), Some("paused" | "needs_review")) {
            config["status"].as_str().unwrap_or("idle")
        } else {
            jobs.first()
                .and_then(|job| job["status"].as_str())
                .filter(|status| matches!(*status, "failed" | "needs_review"))
                .unwrap_or("idle")
        };
        let executions = state
            .store
            .all(crate::kinds::execution::EXECUTION)
            .into_iter()
            .filter(|execution| execution[crate::fields::identity::SESSION_ID] == session_id)
            .take(30)
            .collect::<Vec<_>>();
        let learning = state
            .store
            .all(crate::kinds::job::JOB)
            .into_iter()
            .filter(|job| job["kind"] == "learn" && job["input"][crate::fields::identity::SESSION_ID] == session_id)
            .take(20)
            .collect::<Vec<_>>();
        let run_ids = executions
            .iter()
            .filter_map(|execution| execution["id"].as_str())
            .collect::<HashSet<_>>();
        let operations=state.store.all(crate::kinds::execution::EXECUTION_OPERATION).into_iter()
            .filter(|operation|operation[crate::fields::identity::SESSION_ID]==session_id||operation[crate::fields::identity::RUN_ID].as_str().is_some_and(|run|run_ids.contains(run)))
            .take(60).map(|operation|json!({"id":operation["id"],"runId":operation[crate::fields::identity::RUN_ID],"tool":operation["tool"],"status":operation["status"],
                "startedAt":operation["startedAt"],"finishedAt":operation["finishedAt"],
                "arguments":bounded_json(&operation["arguments"],2000),"result":bounded_json(&operation["result"],6000)})).collect::<Vec<_>>();
        let approvals = state
            .store
            .all(crate::kinds::approval::APPROVAL)
            .into_iter()
            .filter(|approval| approval[crate::fields::identity::SESSION_ID] == session_id)
            .take(20)
            .collect::<Vec<_>>();
        Ok(
            json!({"room":room(&state,&id)?,"sessionId":session_id,"status":status,"activeAgentId":active_agent,"queueDepth":queue_depth,
            "jobs":jobs.iter().take(30).collect::<Vec<_>>(),"executions":executions,"learningJobs":learning,"operations":operations,"approvals":approvals,"usage":state.store.session_usage(session_id)}),
        )
    })())
}

fn bounded_json(value: &Value, limit: usize) -> Value {
    let text = value.to_string();
    if text.chars().count() <= limit {
        value.clone()
    } else {
        json!({"preview":text.chars().take(limit).collect::<String>(),"truncated":true})
    }
}
