//! Single, portable admission cursor for each agent turn lane.
//! The Host retains streaming wire framing; Algorithm owns decision policy.
//! Neither is allowed to implement a different step/cancel/model-call clock.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum DriveAdmission {Next(usize),Cancelled,Exhausted}
#[derive(Clone,Debug)]
pub struct HarnessDrive {
    step:usize,
    max_steps:usize,
}
impl HarnessDrive {
    /// `completed_steps` comes from a trusted durable Snapshot, not an LLM.
    pub fn resume(max_steps:usize,completed_steps:usize)->Result<Self,String>{
        if max_steps==0||completed_steps>max_steps||max_steps>200{
            return Err("Invalid shared Harness step range".into());
        }
        Ok(Self{step:completed_steps,max_steps})
    }
    pub fn new(max_steps:usize)->Result<Self,String>{
        Self::resume(max_steps,0)
    }
    /// Called BEFORE requesting a provider generation. A cancellation or
    /// hard budget never yields a Next permit.
    pub fn admit(&mut self,cancelled:bool,model_calls:usize,max_model_calls:usize)
        ->DriveAdmission{
        if cancelled{return DriveAdmission::Cancelled;}
        if self.step>=self.max_steps||model_calls>=max_model_calls{
            return DriveAdmission::Exhausted;
        }
        let step=self.step;
        self.step+=1;
        DriveAdmission::Next(step)
    }
    pub fn completed_steps(&self)->usize{self.step}
}
/// A single write-ahead model-dispatch operator for every native, Chat,
/// Room and streamed provider route. The Host supplies only a model adapter.
pub enum ModelAttempt<T> {
    Completed(T),
    Cancelled,
    OwnerChanged,
    /// No replay is permitted: the provider may have already consumed tokens.
    Uncertain(String),
}

/// Persist an in-flight marker BEFORE allowing a paid model call. Recheck
/// cancellation / owner correction after persistence, then invoke the model.
/// On success the caller MUST durably settle usage and the complete model
/// observation BEFORE clearing the in-flight marker. On error preserve it:
/// replaying a partially observed paid generation would double-spend.
pub async fn dispatch_model_turn<T,F,Fut>(
    journal:&dyn crate::Journal,
    snapshot:&mut crate::Snapshot,
    expected_directive:Option<&str>,
    invoke:F,
)->Result<ModelAttempt<T>,String>
where F:FnOnce()->Fut,Fut:std::future::Future<Output=Result<T,String>>
{
    if !matches!(snapshot.status,crate::Status::Running)
        || snapshot.model_in_flight || !snapshot.in_flight.is_empty() {
        return Err("An unresolved effect or terminal run cannot admit another model call".into());
    }
    snapshot.model_in_flight=true;
    journal.save(snapshot)?;
    match crate::dispatch_fence(journal,&snapshot.id,expected_directive)?{
        crate::DispatchFence::Cancelled=>{
            release_unstarted_model(journal,snapshot)?;
            return Ok(ModelAttempt::Cancelled);
        },
        crate::DispatchFence::OwnerChanged=>{
            release_unstarted_model(journal,snapshot)?;
            return Ok(ModelAttempt::OwnerChanged);
        },
        crate::DispatchFence::Proceed=>{}
    }
    match invoke().await {
        Ok(result)=>Ok(ModelAttempt::Completed(result)),
        Err(error)=>Ok(ModelAttempt::Uncertain(error)),
    }
}
/// Release a paid-call intent only before the provider has been invoked.
/// Keep the original fence if the durable update itself fails.
fn release_unstarted_model(journal:&dyn crate::Journal,snapshot:&mut crate::Snapshot)->Result<(),String>{
    snapshot.model_in_flight=false;
    if let Err(error)=journal.save(snapshot){
        snapshot.model_in_flight=true;
        return Err(error);
    }
    Ok(())
}

/// Persist provider usage and the validated model decision in the SAME
/// checkpoint that releases the paid-generation fence. Chat and native SDK
/// hosts may format their own messages, but neither may clear this marker
/// without recording the model observation. A failed journal write restores
/// the in-memory fence so no caller can continue to dispatch effects.
pub fn settle_model_turn(
    journal:&dyn crate::Journal,
    snapshot:&mut crate::Snapshot,
    decision:crate::Decision,
)->Result<(),String>{
    if !snapshot.model_in_flight {
        return Err("Cannot settle a model turn without a durable generation intent".into());
    }
    snapshot.decision_tape.push(decision);
    snapshot.model_in_flight=false;
    if let Err(error)=journal.save(snapshot) {
        snapshot.model_in_flight=true;
        snapshot.decision_tape.pop();
        return Err(error);
    }
    Ok(())
}
/// A model response was received, accounted for, but its decision is rejected
/// (for example, malformed tool JSON or an over-budget answer). The caller
/// must journal the actual usage and rejection reason in Snapshot status,
/// checks or the host execution record BEFORE releasing the paid-call fence.
/// Rejection never creates an executable decision or a success receipt.
pub fn settle_rejected_model_turn(
    journal:&dyn crate::Journal,
    snapshot:&mut crate::Snapshot,
)->Result<(),String>{
    if !snapshot.model_in_flight {
        return Err("Cannot discard a model response without a durable generation intent".into());
    }
    snapshot.model_in_flight=false;
    if let Err(error)=journal.save(snapshot) {
        snapshot.model_in_flight=true;
        return Err(error);
    }
    Ok(())
}
#[cfg(test)]
mod tests{
    use super::*;
    struct ModelJournal{
        seen:std::sync::Mutex<Vec<crate::Snapshot>>,
        cancel_after_intent:bool,
        directive:Option<String>,
        cancel:std::sync::atomic::AtomicBool
    }
    impl crate::Journal for ModelJournal {
        fn save(&self,snapshot:&crate::Snapshot)->Result<(),String>{
            self.seen.lock().unwrap().push(snapshot.clone());
            if self.cancel_after_intent && snapshot.model_in_flight {
                self.cancel.store(true,std::sync::atomic::Ordering::SeqCst);
            }
            Ok(())
        }
        fn cancelled(&self,_:&str)->bool{
            self.cancel.load(std::sync::atomic::Ordering::SeqCst)
        }
        fn directive(&self,_:&str)->Result<Option<String>,String>{
            Ok(self.directive.clone())
        }
    }
    fn snapshot()->crate::Snapshot{
        crate::Snapshot::from_request(&crate::RunRequest{
            id:"model-protected".into(),instruction:"Answer".into(),
            owner_instructions:String::new(),strategy:crate::Strategy::Balanced,
            limits:crate::Limits::default(),allowed_tools:Vec::new(),
            checks:Vec::new(),require_evidence:false
        })
    }
    fn ready<T>(f:impl std::future::Future<Output=T>)->T{
        use std::future::Future;
        let waker=std::task::Waker::noop();
        let mut cx=std::task::Context::from_waker(waker);
        let mut future=Box::pin(f);
        match Future::poll(future.as_mut(),&mut cx){
            std::task::Poll::Ready(v)=>v,
            std::task::Poll::Pending=>panic!("expected an immediate test future")
        }
    }
    #[test] fn model_dispatch_denies_post_journal_cancel_without_making_api_call(){
        let journal=ModelJournal{seen:std::sync::Mutex::new(Vec::new()),
            cancel_after_intent:true,directive:None,
            cancel:std::sync::atomic::AtomicBool::new(false)};
        let mut run=snapshot();
        let called=std::sync::atomic::AtomicBool::new(false);
        let outcome=ready(dispatch_model_turn(&journal,&mut run,None,
            ||async{
                called.store(true,std::sync::atomic::Ordering::SeqCst);
                Ok::<_,String>("model text")
            })).unwrap();
        assert!(matches!(outcome,ModelAttempt::Cancelled));
        assert!(!called.load(std::sync::atomic::Ordering::SeqCst));
        assert!(!run.model_in_flight);
        assert_eq!(journal.seen.lock().unwrap().len(),2);
    }
    #[test] fn successful_model_call_preserves_uncertain_marker_until_owner_settlement(){
        let journal=ModelJournal{seen:std::sync::Mutex::new(Vec::new()),
            cancel_after_intent:false,directive:None,
            cancel:std::sync::atomic::AtomicBool::new(false)};
        let mut run=snapshot();
        let outcome=ready(dispatch_model_turn(&journal,&mut run,None,
            ||async{Ok::<_,String>("verified text")})).unwrap();
        assert!(matches!(outcome,ModelAttempt::Completed("verified text")));
        assert!(run.model_in_flight);
        assert_eq!(journal.seen.lock().unwrap().len(),1);
        run.model_calls+=1;
        run.model_in_flight=false;
        crate::Journal::save(&journal,&run).unwrap();
        assert_eq!(journal.seen.lock().unwrap()[1].model_calls,1);
    }
    #[test] fn failed_paid_call_stays_unknown_and_owner_change_never_dispatches(){
        let journal=ModelJournal{seen:std::sync::Mutex::new(Vec::new()),
            cancel_after_intent:false,directive:Some("corrected".into()),
            cancel:std::sync::atomic::AtomicBool::new(false)};
        let mut run=snapshot();
        let corrected=ready(dispatch_model_turn(&journal,&mut run,None,
            ||async{Ok::<_,String>(())})).unwrap();
        assert!(matches!(corrected,ModelAttempt::OwnerChanged));
        assert!(!run.model_in_flight);
        let failed=ready(dispatch_model_turn(&journal,&mut run,Some("corrected"),
            ||async{Err::<(),String>("connection died after charge".into())})).unwrap();
        assert!(matches!(failed,ModelAttempt::Uncertain(_)));
        assert!(run.model_in_flight);
    }
    #[test] fn repeated_model_admission_never_overwrites_unresolved_fences(){
        let journal=ModelJournal{seen:std::sync::Mutex::new(Vec::new()),
            cancel_after_intent:false,directive:None,
            cancel:std::sync::atomic::AtomicBool::new(false)};
        let mut run=snapshot();
        run.model_in_flight=true;
        let called=std::sync::atomic::AtomicBool::new(false);
        assert!(ready(dispatch_model_turn(&journal,&mut run,None,||async{
            called.store(true,std::sync::atomic::Ordering::SeqCst);
            Ok::<_,String>(())
        })).is_err());
        assert!(run.model_in_flight);
        run.model_in_flight=false;
        run.in_flight.push(crate::Action{id:"pending".into(),tool:"workspace_write".into(),
            arguments:serde_json::json!({}),depends_on:Vec::new()});
        assert!(ready(dispatch_model_turn(&journal,&mut run,None,||async{
            called.store(true,std::sync::atomic::Ordering::SeqCst);
            Ok::<_,String>(())
        })).is_err());
        run.in_flight.clear();run.status=crate::Status::Completed;
        assert!(ready(dispatch_model_turn(&journal,&mut run,None,||async{
            called.store(true,std::sync::atomic::Ordering::SeqCst);
            Ok::<_,String>(())
        })).is_err());
        assert!(!called.load(std::sync::atomic::Ordering::SeqCst));
        assert!(journal.seen.lock().unwrap().is_empty());
    }
    #[test] fn paid_model_settlement_is_atomic_and_cannot_repeat() {
        let journal=ModelJournal{seen:std::sync::Mutex::new(Vec::new()),
            cancel_after_intent:false,directive:None,
            cancel:std::sync::atomic::AtomicBool::new(false)};
        let mut run=snapshot();
        let outcome=ready(dispatch_model_turn(&journal,&mut run,None,
            ||async{Ok::<_,String>("answer")})).unwrap();
        assert!(matches!(outcome,ModelAttempt::Completed("answer")));
        run.model_calls=1;
        run.charged_tokens=17;
        settle_model_turn(&journal,&mut run,crate::Decision{
            plan:Vec::new(),actions:Vec::new(),answer:Some("answer".into())
        }).unwrap();
        assert!(!run.model_in_flight);
        assert_eq!(run.decision_tape.len(),1);
        let saved=journal.seen.lock().unwrap();
        assert_eq!(saved.len(),2);
        assert!(saved[0].model_in_flight);
        assert!(!saved[1].model_in_flight);
        assert_eq!(saved[1].model_calls,1);
        assert_eq!(saved[1].charged_tokens,17);
        assert_eq!(saved[1].decision_tape[0].answer.as_deref(),Some("answer"));
        drop(saved);
        assert!(settle_model_turn(&journal,&mut run,crate::Decision{
            plan:Vec::new(),actions:Vec::new(),answer:Some("duplicate".into())
        }).is_err());
        assert_eq!(run.decision_tape.len(),1);
    }
    #[test] fn failed_settlement_keeps_the_paid_generation_fenced() {
        struct RejectRelease;
        impl crate::Journal for RejectRelease {
            fn save(&self, snapshot:&crate::Snapshot)->Result<(),String>{
                if snapshot.model_in_flight {Ok(())}
                else {Err("simulated lost journal write".into())}
            }
        }
        let mut run=snapshot();
        run.model_in_flight=true;
        run.model_calls=1;
        run.charged_tokens=52;
        let outcome=settle_model_turn(&RejectRelease,&mut run,crate::Decision{
            plan:Vec::new(),actions:Vec::new(),answer:Some("uncommitted".into())
        });
        assert!(outcome.is_err());
        assert!(run.model_in_flight);
        assert!(run.decision_tape.is_empty());
        assert_eq!(run.charged_tokens,52);
    }
    #[test]fn shared_cursor_is_deterministic_across_chat_and_native_resume(){
        let mut first=HarnessDrive::new(3).unwrap();
        assert_eq!(first.admit(false,0,3),DriveAdmission::Next(0));
        assert_eq!(first.admit(false,1,3),DriveAdmission::Next(1));
        let mut recovered=HarnessDrive::resume(3,first.completed_steps()).unwrap();
        assert_eq!(recovered.admit(false,2,3),DriveAdmission::Next(2));
        assert_eq!(recovered.admit(false,2,3),DriveAdmission::Exhausted);
        assert_eq!(recovered.admit(true,2,3),DriveAdmission::Cancelled);
    }
    #[test]fn denied_generation_never_consumes_an_admission(){
        let mut drive=HarnessDrive::new(1).unwrap();
        assert_eq!(drive.admit(true,0,1),DriveAdmission::Cancelled);
        assert_eq!(drive.completed_steps(),0);
        assert_eq!(drive.admit(false,1,1),DriveAdmission::Exhausted);
        assert_eq!(drive.completed_steps(),0);
        assert_eq!(drive.admit(false,0,1),DriveAdmission::Next(0));
        assert_eq!(drive.completed_steps(),1);
    }
    #[test]fn resume_rejects_impossible_checkpoints(){
        assert!(HarnessDrive::resume(5,6).is_err());
        assert!(HarnessDrive::new(0).is_err());
        assert!(HarnessDrive::new(201).is_err());
    }
    #[test]
    fn rejected_paid_reply_preserves_usage_and_cannot_be_replayed_as_decision(){
        let journal=ModelJournal{seen:std::sync::Mutex::new(Vec::new()),
            cancel_after_intent:false,directive:None,
            cancel:std::sync::atomic::AtomicBool::new(false)};
        let mut run=snapshot();
        run.model_in_flight=true;
        run.charged_tokens=314;
        run.model_calls=1;
        run.error=Some("Invalid streamed tool arguments".into());
        settle_rejected_model_turn(&journal,&mut run).unwrap();
        assert!(!run.model_in_flight);
        assert_eq!(run.charged_tokens,314);
        assert_eq!(run.model_calls,1);
        assert!(run.decision_tape.is_empty());
        assert_eq!(journal.seen.lock().unwrap()[0].error.as_deref(),
            Some("Invalid streamed tool arguments"));
        assert!(settle_rejected_model_turn(&journal,&mut run).is_err());
    }

    #[test]
    fn rejected_reply_failed_persistence_retains_paid_fence(){
        struct RejectRelease;
        impl crate::Journal for RejectRelease {
            fn save(&self,snapshot:&crate::Snapshot)->Result<(),String>{
                if snapshot.model_in_flight{Ok(())}
                else{Err("checkpoint cannot be saved".into())}
            }
        }
        let mut run=snapshot();
        run.model_in_flight=true;
        run.charged_tokens=314;
        let result=settle_rejected_model_turn(&RejectRelease,&mut run);
        assert!(result.is_err());
        assert!(run.model_in_flight);
        assert!(run.decision_tape.is_empty());
        assert_eq!(run.charged_tokens,314);
    }

}
