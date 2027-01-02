//! Recovery from durable program and native checkpoints.
use super::*;

/// Restores a durable program/adaptation checkpoint approved by startup wake.
pub(super) fn restore_program_state(
    state: &AppState,
    task_id: &str,
    execution_id: &str,
    program: &Value,
) -> Result<(), String> {
    let source = state
        .store
        .executions_for_task(task_id)
        .map_err(|error| format!("재개 기록 조회 실패: {error}"))?
        .into_iter()
        .filter(|execution| {
            execution["id"].as_str() != Some(execution_id)
                && execution["taskId"].as_str() == Some(task_id)
                && execution["status"].as_str() == Some("interrupted")
                && execution["programResumeApproved"].as_bool() == Some(true)
        })
        .max_by_key(|execution| {
            execution["startedAt"].as_str().unwrap_or("").to_string()
        });
    let Some(source) = source else {
        return Ok(());
    };
    let checkpoint = &source["programCheckpoint"];
    let revision = checkpoint["programRevision"].as_str().ok_or("재개할 프로그램 버전 누락")?;
    if program["revision"].as_str() != Some(revision)
        && source["revisedProgram"]["revision"].as_str() != Some(revision)
    {
        return Err("프로그램 버전이 변경되어 자동 재개할 수 없습니다.".into());
    }
    if checkpoint["pendingOperationIds"]
        .as_array()
        .is_some_and(|items| !items.is_empty())
    {
        return Err("중단된 program 연산의 결과를 확인해야 합니다.".into());
    }
    let source_id = source["id"].as_str().unwrap_or("");
    state.store.claim_program_resume(&source, execution_id)?;
    state.store.audit(
        "program.resumed",
        json!({"from": source_id, "to": execution_id, "revision": program["revision"]}),
    );
    Ok(())
}

pub(super) fn load_native_checkpoint(state:&AppState,execution_id:&str,input:&str)->Result<dominion_core::hosted::Snapshot,String>{
    match state.store.get(crate::kinds::execution::EXECUTION,execution_id).and_then(|record|record.get("kernelState").cloned()){
        Some(value) if value.get("native").is_some()=>serde_json::from_value(value).map_err(|e|format!("Rust 코어 체크포인트 손상: {e}")),
        _=>dominion_core::hosted::Snapshot::new(execution_id,&bounded_contract_intent(input),80),
    }
}

