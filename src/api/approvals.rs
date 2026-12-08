use crate::state::AppState;
use axum::{extract::{State},http::StatusCode,response::{IntoResponse,Response},Json};
use serde_json::{json,Value};
use super::response::error;

pub async fn list_approvals(State(state): State<AppState>) -> Response {
    match state.store.outstanding_approvals(){
        Ok(pending)=>Json(json!(pending)).into_response(),
        Err(reason)=>error(StatusCode::INTERNAL_SERVER_ERROR,
            &format!("승인 대기 목록을 불러오지 못했습니다: {reason}")),
    }
}

pub async fn resolve_approval(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let id = body
        .get("id")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    let allow = body
        .get("allow")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    if id.is_empty() {
        return error(StatusCode::BAD_REQUEST, "승인 id 가 필요합니다.");
    }
    let Some(record) = state.store.get("approval", &id) else {
        return error(StatusCode::NOT_FOUND, "승인 요청을 찾을 수 없습니다.");
    };
    let current_status = record["status"].as_str().unwrap_or("");
    if !matches!(current_status, "pending" | "interrupted") {
        return Json(json!({
            "ok": record["status"] == "approved",
            "resolved": false,
            "status": record["status"],
            "error": "이미 처리된 승인입니다."
        }))
        .into_response();
    }

    // The live waiter may already be gone (engine restart or timeout). The
    // decision is still stored, so a matching retry can consume it once.
    let has_waiter = state.approvals.lock().unwrap().contains_key(&id);
    let decided_at = chrono::Utc::now().to_rfc3339();
    let Some(saved) = state.store.patch_if(
        "approval",
        &id,
        "status",
        &json!(current_status),
        &json!({
            "status": if allow { "approved" } else { "denied" },
            "decision": if allow { "allow" } else { "deny" },
            "decidedAt": decided_at,
            "orphaned": !has_waiter,
        }),
    ) else {
        return error(
            StatusCode::CONFLICT,
            "다른 요청이 먼저 이 승인을 처리했습니다.",
        );
    };
    let delivered=state.approvals.lock().unwrap().remove(&id)
        .is_some_and(|sender|sender.send(allow).is_ok());
    // A waiter may disappear after we observed it but before it received the
    // decision. Only update orphaned=true for such a failed delivery; the
    // journal must publish the actual persisted outcome, not a stale estimate.
    let committed=if has_waiter&&!delivered {
        state.store.patch_if(
            "approval",&id,"status",
            &json!(if allow { "approved" } else { "denied" }),
            &json!({"orphaned":true}),
        ).unwrap_or(saved)
    }else{saved};
    state.bus.approval(&committed);

    Json(json!({
        "ok": true,
        "resolved": true,
        "status": committed["status"],
        "resumed": delivered,
    }))
    .into_response()
}

// ------------------------------------------------------------------- policy

pub async fn get_policy(State(state): State<AppState>) -> Json<Value> {
    Json(state.store.get("policy", "default").unwrap_or_else(|| {
        json!({
            "autoApproveAll": false,
            "autoApproveMcp": false,
            "autoApprove": []
        })
    }))
}

pub async fn save_policy(State(state): State<AppState>, Json(mut record): Json<Value>) -> Response {
    if !record.is_object() {
        return error(StatusCode::BAD_REQUEST, "권한 정책 JSON 객체가 필요합니다.");
    }
    record["id"] = json!("default");
    let Some(saved) = state.store.put("policy", &record) else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "권한 정책을 저장하지 못했습니다.");
    };
    state.bus.record("policy", &saved);
    Json(saved).into_response()
}

#[cfg(test)]
mod outstanding_approval_api_tests {
    use super::*;
    use crate::{config::Config,db::Store,vault::Vault};
    #[tokio::test]
    async fn closed_approval_waiter_never_reports_false_execution_resume(){
        let dir=std::env::temp_dir().join(format!("dominion-lost-waiter-{}",uuid::Uuid::new_v4()));
        let cfg=Config{port:0,data_dir:dir.clone(),web_dir:dir.join("web"),workspace:dir.clone()};
        let state=AppState::new(cfg.clone(),Store::open(&cfg.db_path()).unwrap(),
            Vault::open(&cfg.key_path()));
        state.store.put("approval",&json!({"id":"lost","status":"pending","tool":"workspace_write"})).unwrap();
        let (tx,rx)=tokio::sync::oneshot::channel();
        drop(rx);
        state.approvals.lock().unwrap().insert("lost".into(),tx);
        let response=resolve_approval(State(state.clone()),
            Json(json!({"id":"lost","allow":true}))).await;
        let body=axum::body::to_bytes(response.into_body(),65536).await.unwrap();
        let outcome:Value=serde_json::from_slice(&body).unwrap();
        assert_eq!(outcome["resolved"],true);
        assert_eq!(outcome["resumed"],false);
        assert_eq!(state.store.get("approval","lost").unwrap()["orphaned"],true);
        assert!(state.approvals.lock().unwrap().is_empty());
        drop(state);
        let _=std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn an_owner_can_review_and_resolve_a_background_approval_without_opening_its_chat(){
        let dir=std::env::temp_dir().join(format!("dominion-approval-board-{}",uuid::Uuid::new_v4()));
        let cfg=Config{port:0,data_dir:dir.clone(),web_dir:dir.join("web"),workspace:dir.clone()};
        let state=AppState::new(cfg.clone(),Store::open(&cfg.db_path()).unwrap(),
            Vault::open(&cfg.key_path()));
        for (id,status) in [
            ("private-pending","pending"),("broken-worker","interrupted"),
            ("old-completed","approved")
        ]{
            state.store.put("approval",&json!({"id":id,"status":status,
                "sessionId":"owner-background","tool":"workspace_write",
                "args":{"path":"report.txt"}})).unwrap();
        }
        let response=list_approvals(State(state.clone())).await;
        assert_eq!(response.status(),StatusCode::OK);
        let bytes=axum::body::to_bytes(response.into_body(),65536).await.unwrap();
        let pending:Vec<Value>=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(pending.len(),2);
        assert!(pending.iter().any(|row|row["id"]=="private-pending"));
        assert!(pending.iter().any(|row|row["id"]=="broken-worker"));
        assert!(!pending.iter().any(|row|row["id"]=="old-completed"));

        let accepted=resolve_approval(State(state.clone()),
            Json(json!({"id":"private-pending","allow":true}))).await;
        assert_eq!(accepted.status(),StatusCode::OK);
        assert_eq!(state.store.get("approval","private-pending").unwrap()["status"],"approved");
        assert_eq!(state.store.get("approval","private-pending").unwrap()["orphaned"],true,
            "no live waiter means acceptance was persisted, not delivered");
        let repeated=resolve_approval(State(state.clone()),
            Json(json!({"id":"private-pending","allow":false}))).await;
        let repeated_bytes=axum::body::to_bytes(repeated.into_body(),65536).await.unwrap();
        let repeated:Value=serde_json::from_slice(&repeated_bytes).unwrap();
        assert_eq!(repeated["resolved"],false);
        assert_eq!(state.store.get("approval","private-pending").unwrap()["status"],"approved");
        let remaining=list_approvals(State(state.clone())).await;
        let bytes=axum::body::to_bytes(remaining.into_body(),65536).await.unwrap();
        let remaining:Vec<Value>=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(remaining.len(),1);
        assert_eq!(remaining[0]["id"],"broken-worker");
        drop(state);
        let _=std::fs::remove_dir_all(dir);
    }
}
