//! Durable, dependency-aware tool execution lane shared by native chat and
//! structured model planners. The host owns permissions and read classification.
//! Completed receipts are the recovery authority; no side effects are replayed.
use crate::{Action, Dispatcher, Journal, Receipt, Snapshot, Status};
use futures_util::future::join_all;
use serde_json::json;
use std::collections::HashSet;

/// Commit only receipts matching the exact dispatched operation identities. The model can
/// neither fabricate an unrelated receipt nor release an uncertain effect.
/// If persistence fails, preserve the original write-ahead state in memory.
pub fn settle_tool_batch(
    journal:&dyn Journal,run:&mut Snapshot,receipts:Vec<Receipt>
)->Result<(),String>{
    let mut ids=HashSet::new();
    if run.model_in_flight||run.in_flight.is_empty()
        || run.in_flight.len()!=receipts.len()
        || run.in_flight.iter().zip(&receipts).any(|(action,receipt)|
            action.id!=receipt.id || action.tool!=receipt.tool
            || action.arguments!=receipt.arguments || receipt.step!=run.step
            || !ids.insert(&receipt.id)
            || run.receipts.iter().any(|prior|prior.id==receipt.id))
    {
        return Err("Tool settlement does not match the pending operation fence".into());
    }
    let original=std::mem::take(&mut run.in_flight);
    let previous_len=run.receipts.len();
    run.receipts.extend(receipts);
    if let Err(error)=journal.save(run){
        run.receipts.truncate(previous_len);
        run.in_flight=original;
        return Err(error);
    }
    Ok(())
}

/// Release a tool intent only when execution has not started.
pub fn release_undispatched_tools(journal:&dyn Journal,run:&mut Snapshot)->Result<(),String>{
    let original=std::mem::take(&mut run.in_flight);
    if let Err(error)=journal.save(run){
        run.in_flight=original;
        return Err(error);
    }
    Ok(())
}

pub async fn dispatch_batch<D: Dispatcher>(
    run: &mut Snapshot, actions: &[Action], dispatcher: &D, journal: &dyn Journal,
) -> Result<Vec<Result<D::Output, String>>, String> {
    if !matches!(run.status, Status::Running) {
        return Err("종료된 실행에 도구를 추가할 수 없습니다.".into());
    }
    if journal.cancelled(&run.id) {
        return Err("실행이 취소되었습니다.".into());
    }
    if !run.in_flight.is_empty() {
        return Err("이전 도구 실행의 결과를 먼저 확인해야 합니다.".into());
    }
    // A model that may still be in flight has not produced a committed
    // decision yet. A caller must settle that paid observation before the
    // shared tool lane can perform even a read, much less a side effect.
    if run.model_in_flight {
        return Err("모델 응답의 영속 기록을 완료하기 전에는 도구를 실행할 수 없습니다.".into());
    }
    // A new owner directive invalidates the entire pending batch.
    // Recheck between checkpoints: earlier tool receipts remain durable,
    // but no later side effect may execute under the abandoned instruction.
    let planned_directive = journal.directive(&run.id)?;
    let mut ids = HashSet::new();
    for action in actions {
        if action.id.trim().is_empty() || action.id.len() > 128
            || !ids.insert(action.id.clone())
            || run.receipts.iter().any(|receipt| receipt.id == action.id) {
            return Err("중복되거나 비어 있는 도구 실행 ID입니다.".into());
        }
        // An action may depend on a previous successful receipt OR an
        // earlier action in this batch. Forward dependencies are rejected.
        for dependency in &action.depends_on {
            if dependency == &action.id || (!ids.contains(dependency)
                && !run.receipts.iter().any(|receipt|
                    &receipt.id == dependency && receipt.success)) {
                return Err(format!("도구 실행의 선행 조건이 충족되지 않았습니다: {}", action.id));
            }
        }
    }
    let mut outputs = Vec::with_capacity(actions.len());
    let mut cursor = 0usize;
    while cursor < actions.len() {
        if journal.cancelled(&run.id) {
            return Err("실행이 취소되었습니다.".into());
        }
        if journal.directive(&run.id)? != planned_directive {
            return Err("작업 지시가 변경되어 기존 도구 계획을 중단했습니다.".into());
        }
        let parallel_end = crate::read_batch_end(
            actions, cursor, dispatcher.max_parallel_reads().clamp(1, 16),
            |action| dispatcher.is_read_only(action),
        );
        // A dependent read cannot start in parallel with the producer.
        let mut end = cursor + 1;
        while end < parallel_end && !actions[end].depends_on.iter().any(
            |dependency| actions[cursor..end].iter().any(|earlier|&earlier.id == dependency)
        ) { end += 1; }
        let group = &actions[cursor..end];
        if group.iter().any(|action| action.depends_on.iter().any(|dependency|
            !run.receipts.iter().any(|receipt|
                &receipt.id == dependency && receipt.success))) {
            outputs.extend(actions[cursor..].iter().map(|action|
                Err(format!("Skipped {} because a required tool did not succeed", action.id))));
            break;
        }
        run.in_flight = group.to_vec();
        // Persist intent before starting any tool. A failed save dispatches nothing.
        journal.save(run)?;
        // An instruction may change between planning and the durable fence.
        // No tool has run yet, so release the fence and stop cleanly.
        let cancelled = journal.cancelled(&run.id);
        let redirected = journal.directive(&run.id)? != planned_directive;
        if cancelled || redirected {
            release_undispatched_tools(journal,run)?;
            return Err(if cancelled {"실행이 취소되었습니다."} else {
                "작업 지시가 변경되어 기존 도구 계획을 중단했습니다."
            }.into());
        }
        let results = join_all(group.iter().map(|action| dispatcher.execute(action))).await;
        let mut group_failed = false;
        let mut receipts=Vec::with_capacity(group.len());
        for (action, outcome) in group.iter().zip(results) {
            let (success, observation, output) = match outcome {
                Ok(result) if result.success => (true, result.observation, Ok(result.output)),
                // A completed tool can report failure without a transport error.
                // Preserve its host result so the model sees the observation and
                // can repair the task. The durable receipt remains unsuccessful.
                Ok(result) => (false, result.observation, Ok(result.output)),
                Err(error) => (false, json!({"error":error.clone()}), Err(error)),
            };
            group_failed |= !success;
            receipts.push(Receipt { id: action.id.clone(), tool: action.tool.clone(),
                arguments: action.arguments.clone(), success, result: observation, step: run.step });
            outputs.push(output);
        }
        // The next group may not run if completed receipts cannot be persisted.
        settle_tool_batch(journal,run,receipts)?;
        cursor = end;
        if group_failed {
            // Return an output slot for each skipped action without forging a
            // receipt or reserving an execution that never occurred.
            outputs.extend(actions[cursor..].iter().map(|action|
                Err(format!("Skipped {} after an unsuccessful tool batch", action.id))));
            break;
        }
    }
    Ok(outputs)
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize,Ordering};

    struct NoEffect(AtomicUsize);
    impl Dispatcher for NoEffect {
        type Output = ();
        fn execute<'a>(&'a self,_action:&'a Action)
            -> crate::BoxFuture<'a,Result<crate::DispatchResult<Self::Output>,String>> {
            self.0.fetch_add(1,Ordering::SeqCst);
            Box::pin(async {Ok(crate::DispatchResult {
                output:(),observation:json!({"ok":true}),success:true
            })})
        }
    }
    struct InMemoryJournal;
    impl Journal for InMemoryJournal {
        fn save(&self,_:&Snapshot)->Result<(),String>{Ok(())}
    }
    fn ready<T>(f:impl std::future::Future<Output=T>)->T {
        use std::future::Future;
        let waker=std::task::Waker::noop();
        let mut context=std::task::Context::from_waker(waker);
        let mut pending=Box::pin(f);
        match Future::poll(pending.as_mut(),&mut context) {
            std::task::Poll::Ready(value)=>value,
            std::task::Poll::Pending=>panic!("unexpected pending dispatch")
        }
    }

    struct RejectSettlement;
    impl Journal for RejectSettlement {
        fn save(&self,run:&Snapshot)->Result<(),String>{
            if run.in_flight.is_empty(){Err("disk full".into())}else{Ok(())}
        }
    }
    #[test]
    fn failed_tool_settlement_preserves_fence_and_blocks_replay(){
        let req=crate::RunRequest{
            id:"settle-guard".into(),instruction:"read".into(),owner_instructions:String::new(),
            strategy:crate::Strategy::Balanced,limits:crate::Limits::default(),
            allowed_tools:vec!["read".into()],checks:Vec::new(),require_evidence:false
        };
        let mut run=Snapshot::from_request(&req);
        let dispatcher=NoEffect(AtomicUsize::new(0));
        let actions=[Action{id:"one".into(),tool:"read".into(),arguments:json!({}),depends_on:Vec::new()}];
        assert!(ready(dispatch_batch(&mut run,&actions,&dispatcher,&RejectSettlement)).is_err());
        assert_eq!(run.in_flight.len(),1);
        assert!(run.receipts.is_empty());
        assert!(ready(dispatch_batch(&mut run,&actions,&dispatcher,&InMemoryJournal)).is_err());
        assert_eq!(dispatcher.0.load(Ordering::SeqCst),1);
        let foreign=Receipt{id:"other".into(),tool:"read".into(),arguments:json!({}),
            result:json!({}),success:true,step:0};
        assert!(settle_tool_batch(&InMemoryJournal,&mut run,vec![foreign]).is_err());
        assert!(release_undispatched_tools(&RejectSettlement,&mut run).is_err());
        assert_eq!(run.in_flight[0].id,"one");
    }

    #[test]
    fn settlement_rejects_mismatched_target_arguments_step_and_duplicate_ids() {
        let req=crate::RunRequest {
            id:"exact-settlement".into(),instruction:"publish".into(),
            owner_instructions:String::new(),strategy:crate::Strategy::Balanced,
            limits:crate::Limits::default(),allowed_tools:vec![],checks:vec![],
            require_evidence:false,
        };
        let mut run=Snapshot::from_request(&req);
        run.step=4;
        let action=Action{id:"publish-1".into(),tool:"publish".into(),
            arguments:json!({"id":"original"}),depends_on:vec![]};
        run.in_flight=vec![action.clone()];
        let receipt=Receipt{id:action.id.clone(),tool:action.tool.clone(),
            arguments:action.arguments.clone(),success:true,result:json!({}),step:4};
        let mut wrong_tool=receipt.clone();wrong_tool.tool="delete".into();
        let mut wrong_args=receipt.clone();wrong_args.arguments=json!({"id":"other"});
        let mut wrong_step=receipt.clone();wrong_step.step=3;
        for wrong in [wrong_tool,wrong_args,wrong_step] {
            assert!(settle_tool_batch(&InMemoryJournal,&mut run,vec![wrong]).is_err());
            assert_eq!(run.in_flight.len(),1);
            assert!(run.receipts.is_empty());
        }
        run.in_flight.push(action);
        assert!(settle_tool_batch(&InMemoryJournal,&mut run,
            vec![receipt.clone(),receipt.clone()]).is_err());
        assert_eq!(run.in_flight.len(),2);
        run.in_flight.pop();
        settle_tool_batch(&InMemoryJournal,&mut run,vec![receipt]).unwrap();
        assert!(run.in_flight.is_empty());
        assert_eq!(run.receipts.len(),1);
    }

    #[test]
    fn model_in_flight_blocks_tool_dispatch_before_any_host_effect() {
        let req=crate::RunRequest {
            id:"run-guard".into(),instruction:"read a file".into(),
            owner_instructions:String::new(),strategy:crate::Strategy::Balanced,
            limits:crate::Limits::default(),allowed_tools:vec!["read".into()],
            checks:Vec::new(),require_evidence:false
        };
        let mut run=Snapshot::from_request(&req);
        run.model_in_flight=true;
        let dispatcher=NoEffect(AtomicUsize::new(0));
        let actions=[Action {
            id:"read-1".into(),tool:"read".into(),
            arguments:json!({}),depends_on:Vec::new()
        }];
        let outcome=ready(dispatch_batch(&mut run,&actions,&dispatcher,&InMemoryJournal));
        assert!(outcome.is_err());
        assert!(run.in_flight.is_empty());
        assert!(run.receipts.is_empty());
        assert!(run.model_in_flight);
        assert_eq!(dispatcher.0.load(Ordering::SeqCst),0);
    }
}
