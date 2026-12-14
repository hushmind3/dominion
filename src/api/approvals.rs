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
    // The decision core is shared with the owner relay; this handler only maps
    // its outcome onto HTTP statuses.
    match crate::engine::chat::approval::resolve(&state, &id, allow) {
        Ok((record, delivered)) => Json(json!({
            "ok": true,
            "resolved": true,
            "status": record["status"],
            "resumed": delivered,
        }))
        .into_response(),
        Err(("already_resolved", message)) => {
            let record = state.store.get(crate::kinds::approval::APPROVAL, &id).unwrap_or_default();
            Json(json!({
                "ok": record["status"] == "approved",
                "resolved": false,
                "status": record["status"],
                "error": message,
            }))
            .into_response()
        }
        Err(("not_found", message)) => error(StatusCode::NOT_FOUND, &message),
        Err(("conflict", message)) => error(StatusCode::CONFLICT, &message),
        Err((_, message)) => error(StatusCode::BAD_REQUEST, &message),
    }
}

// ------------------------------------------------------------------- policy

pub async fn get_policy(State(state): State<AppState>) -> Json<Value> {
    Json(state.store.get(crate::kinds::policy::POLICY, "default").unwrap_or_else(|| {
        json!({
            "autoApproveAll": false,
            "autoApproveMcp": false,
            "autoApprove": [],
            // Conservative default: unset policy asks before sensitive
            // work. Report it so every screen shows the truth.
            "autonomyLevel": "minimum",
            "permissionMode": "default",
            "permissionRules": []
        })
    }))
}

pub async fn save_policy(State(state): State<AppState>, Json(record): Json<Value>) -> Response {
    if !record.is_object() {
        return error(StatusCode::BAD_REQUEST, "권한 정책 JSON 객체가 필요합니다.");
    }
    if let Some(mode) = record.get("permissionMode") {
        if !matches!(mode.as_str(), Some("plan" | "default" | "acceptEdits" | "auto" | "dontAsk" | "full")) {
            return error(StatusCode::BAD_REQUEST, "permissionMode은 plan/default/acceptEdits/auto/dontAsk/full 중 하나입니다.");
        }
    }
    if let Some(rules) = record.get("permissionRules") {
        let valid = rules.as_array().is_some_and(|list| list.iter().all(|entry|
            matches!(entry["effect"].as_str(), Some("allow" | "ask" | "deny"))
                && entry["tool"].as_str().is_some_and(|tool| !tool.is_empty())));
        if !valid {
            return error(StatusCode::BAD_REQUEST, "permissionRules는 effect(allow/ask/deny)와 tool을 가진 배열이어야 합니다.");
        }
    }
    if let Some(level) = record.get("autonomyLevel") {
        if !matches!(level.as_str(), Some("minimum" | "middle" | "maximum" | "full")) {
            return error(StatusCode::BAD_REQUEST, "autonomyLevel은 minimum/middle/maximum/full 중 하나입니다.");
        }
    }
    // Merge over the stored policy so a partial save (chat permission mode,
    // settings toggles) cannot silently wipe fields another screen set.
    let mut merged = state
        .store
        .get(crate::kinds::policy::POLICY, "default")
        .unwrap_or_else(|| json!({}));
    if let (Some(base), Some(patch)) = (merged.as_object_mut(), record.as_object()) {
        for (key, value) in patch {
            base.insert(key.clone(), value.clone());
        }
    } else {
        merged = record.clone();
    }
    // Downgrading the mode must actually tighten: stale auto-approve
    // grants from a looser mode are cleared unless this same save
    // explicitly re-grants them. Merge-keep would let an old
    // autoApprove/autoApproveMcp outvote plan/default (toggle audit P0).
    match record.get("permissionMode").and_then(|m| m.as_str()) {
        Some("plan" | "default") => {
            if record.get("autoApprove").is_none() {
                merged["autoApprove"] = json!([]);
            }
            if record.get("autoApproveMcp").is_none() {
                merged["autoApproveMcp"] = json!(false);
            }
            if record.get("autoApproveAll").is_none() {
                merged["autoApproveAll"] = json!(false);
            }
        }
        Some("acceptEdits") => {
            if record.get("autoApproveMcp").is_none() {
                merged["autoApproveMcp"] = json!(false);
            }
            if record.get("autoApproveAll").is_none() {
                merged["autoApproveAll"] = json!(false);
            }
        }
        _ => {}
    }
    merged["id"] = json!("default");
    let Some(saved) = state.store.put(crate::kinds::policy::POLICY, &merged) else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "권한 정책을 저장하지 못했습니다.");
    };
    state.bus.record(crate::kinds::policy::POLICY, &saved);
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
        state.store.put(crate::kinds::approval::APPROVAL,&json!({"id":"lost","status":"pending","tool":"workspace_write"})).unwrap();
        let (tx,rx)=tokio::sync::oneshot::channel();
        drop(rx);
        state.approvals.lock().unwrap().insert("lost".into(),tx);
        let response=resolve_approval(State(state.clone()),
            Json(json!({"id":"lost","allow":true}))).await;
        let body=axum::body::to_bytes(response.into_body(),65536).await.unwrap();
        let outcome:Value=serde_json::from_slice(&body).unwrap();
        assert_eq!(outcome["resolved"],true);
        assert_eq!(outcome["resumed"],false);
        assert_eq!(state.store.get(crate::kinds::approval::APPROVAL,"lost").unwrap()["orphaned"],true);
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
            state.store.put(crate::kinds::approval::APPROVAL,&json!({"id":id,"status":status,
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
        assert_eq!(state.store.get(crate::kinds::approval::APPROVAL,"private-pending").unwrap()["status"],"approved");
        assert_eq!(state.store.get(crate::kinds::approval::APPROVAL,"private-pending").unwrap()["orphaned"],true,
            "no live waiter means acceptance was persisted, not delivered");
        let repeated=resolve_approval(State(state.clone()),
            Json(json!({"id":"private-pending","allow":false}))).await;
        let repeated_bytes=axum::body::to_bytes(repeated.into_body(),65536).await.unwrap();
        let repeated:Value=serde_json::from_slice(&repeated_bytes).unwrap();
        assert_eq!(repeated["resolved"],false);
        assert_eq!(state.store.get(crate::kinds::approval::APPROVAL,"private-pending").unwrap()["status"],"approved");
        let remaining=list_approvals(State(state.clone())).await;
        let bytes=axum::body::to_bytes(remaining.into_body(),65536).await.unwrap();
        let remaining:Vec<Value>=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(remaining.len(),1);
        assert_eq!(remaining[0]["id"],"broken-worker");
        drop(state);
        let _=std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn downgrading_permission_mode_clears_stale_auto_approve_grants(){
        // Toggle audit P0: plan/default must actually tighten. A merge
        // save that kept autoApprove/autoApproveMcp let old grants
        // outvote the tighter mode.
        let dir=std::env::temp_dir().join(format!("dominion-policy-downgrade-{}",uuid::Uuid::new_v4()));
        let cfg=Config{port:0,data_dir:dir.clone(),web_dir:dir.join("web"),workspace:dir.clone()};
        let state=AppState::new(cfg.clone(),Store::open(&cfg.db_path()).unwrap(),
            Vault::open(&cfg.key_path()));
        state.store.put(crate::kinds::policy::POLICY,&json!({
            "id":"default","permissionMode":"auto","autonomyLevel":"maximum",
            "autoApprove":["workspace_write","shell_exec"],
            "autoApproveMcp":true,"autoApproveAll":true})).unwrap();
        let response=save_policy(State(state.clone()),
            Json(json!({"id":"default","permissionMode":"plan","autonomyLevel":"minimum"}))).await;
        assert_eq!(response.status(),StatusCode::OK);
        let saved=state.store.get(crate::kinds::policy::POLICY,"default").unwrap();
        assert_eq!(saved["permissionMode"],"plan");
        assert_eq!(saved["autoApprove"],json!([]));
        assert_eq!(saved["autoApproveMcp"],false);
        assert_eq!(saved["autoApproveAll"],false);
        // Explicit re-grant in the same save is honored.
        let response=save_policy(State(state.clone()),
            Json(json!({"id":"default","permissionMode":"default",
                "autoApprove":["workspace_read"]}))).await;
        assert_eq!(response.status(),StatusCode::OK);
        let saved=state.store.get(crate::kinds::policy::POLICY,"default").unwrap();
        assert_eq!(saved["autoApprove"],json!(["workspace_read"]));
        drop(state);
        let _=std::fs::remove_dir_all(dir);
    }
}
