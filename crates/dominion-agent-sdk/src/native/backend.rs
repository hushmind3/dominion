//! Adapter to the original branch2 Driver and SDK execution entry point.
use super::*;
pub(super) const ENGINE_ID:&str="dominion-branch2-native-v2";
use crate::{ModelPort,ToolPort,ModelResponse as PortResponse,ToolRequest as PortCall};
/// Discard settled model input copies, not evidence receipts. Repeated
/// full transcripts otherwise make long-running checkpoint size quadratic.
pub(super) fn compact_completed_model_intents(events:&mut [Value]){
    for item in events{
        if item["phase"]=="model_intent"{
            if let Some(fields)=item.as_object_mut(){
                fields.remove("transcript");
                fields.remove("catalog");
            }
        }
    }
}
struct Audit<'a> { session:&'a Session<'a>, events:Mutex<Vec<Value>> }
impl Audit<'_> {
    // Read settled receipts from the native driver's audit; proposals are
    // not successes. Keep only exact arguments/IDs and the observed outcome.
    fn observations(&self)->Result<Vec<Value>,String>{
        let events=self.events.lock().map_err(|_|"audit lock poisoned".to_string())?;
        let mut intents=std::collections::HashMap::<&str,(&Value,usize)>::new();
        let mut receipts=Vec::new();let mut step=0usize;
        for event in events.iter(){
            match event["phase"].as_str(){
                Some("model_intent")=>step+=1,
                Some("tool_intent")=>{
                    if let Some(id)=event["id"].as_str(){intents.insert(id,(event,step));}
                },
                Some("tool_observed")=>{
                    if let Some(id)=event["id"].as_str(){
                        if let Some((intent,step))=intents.remove(id){
                            receipts.push(json!({"id":id,"tool":intent["name"],"arguments":intent["arguments"],
                                "success":event["success"],"result":event["result"],"step":step}));
                        }
                    }
                },
                _=>{},
            }
        }
        Ok(receipts)
    }
    fn record(&self,event:Value)->Result<(),String>{
        let mut events=self.events.lock().map_err(|_|"audit lock poisoned".to_string())?;
        // A completed model call no longer needs the previous *full*
        // transcript/catalog checkpoint. Preserve the intent marker, tool
        // receipts and ordering, and keep the latest transcript only while
        // the provider has not yet returned (safe suspend boundary).
        if event["phase"]=="model_observed"{
            compact_completed_model_intents(&mut events);
        }
        events.push(event);
        self.session.save(json!({"phase":"driver","journal":&*events}))
    }
}
struct Model<'a>(&'a Audit<'a>);
impl ModelPort for Model<'_> {
    async fn complete(&mut self,history:&[Value],visible:&[Value])->Result<PortResponse,String>{
        self.0.record(json!({"phase":"model_intent","transcript":history,"catalog":visible}))?;
        let response=self.0.session.model(history.to_vec(),visible.to_vec(),if self.0.session.options.provider_context.is_some(){self.0.observations()?}else{vec![]}).await?;
        self.0.record(json!({"phase":"model_observed","content":response.content,
            "calls":response.calls.iter().map(|c|json!({"id":c.id,"name":c.name,"arguments":c.arguments})).collect::<Vec<_>>(),
            "inputTokens":response.input_tokens,"outputTokens":response.output_tokens}))?;
        Ok(PortResponse{content:response.content,calls:response.calls.into_iter().map(|c|PortCall{id:c.id,name:c.name,arguments:c.arguments}).collect()})
    }
    async fn verify_candidate(&mut self,answer:&str)->Result<Option<String>,String>{
        self.0.record(json!({"phase":"candidate","answer":answer}))?;
        Ok(match self.0.session.verify_candidate(answer).await?{
            Verification::Accept=>None,Verification::Reject(reason)=>Some(reason)
        })
    }
    fn cancelled(&self)->bool {self.0.session.cancelled()}
}
struct Tools<'a>(&'a Audit<'a>);
impl ToolPort for Tools<'_> {
    async fn dispatch(&mut self,call:&PortCall)->Result<Value,String>{
        self.0.record(json!({"phase":"tool_intent","id":call.id,"name":call.name,"arguments":call.arguments}))?;
        let result=self.0.session.tool(ToolCall{id:call.id.clone(),name:call.name.clone(),arguments:call.arguments.clone()}).await?;
        let value=result.observation();
        self.0.record(json!({"phase":"tool_observed","id":call.id,"result":value,"success":result.success}))?;
        Ok(value)
    }
    fn cancelled(&self)->bool {self.0.session.cancelled()}
}
pub(super) async fn execute(session:&Session<'_>,restored:Option<Value>)->Result<String,String>{
    let r=session.request;
    let (events,mut history)=match restored{
        Some(saved)=>{
            if saved["phase"]!="suspended_driver"{return Err("invalid suspended driver state".into());}
            (saved["journal"].as_array().ok_or("missing driver journal")?.clone(),
             saved["transcript"].as_array().ok_or("missing driver transcript")?.clone())
        },
        None=>(vec![],r.initial_messages()),
    };
    let used=session.meter()?;
    let audit=Audit{session,events:Mutex::new(events)};
    let mut model=Model(&audit);
    let mut tools=Tools(&audit);
    let mut policy=crate::workflows::ReActLoop{completed_rounds:used.model_calls};
    let catalog=r.catalog();
    let result=crate::execute(&mut policy,&mut model,&mut tools,&mut history,&catalog,
        crate::RunOptions{max_model_rounds:r.limits.max_model_calls.saturating_sub(used.model_calls),tool_budget:r.limits.max_tool_calls.saturating_sub(used.tool_calls),
            tools_enabled:!catalog.is_empty(),has_plan:false}).await?;
    audit.record(json!({"phase":"candidate","transcript":history,"answer":result.response}))?;
    Ok(result.response)
}

pub(super) fn suspend_state(state:&Value,_meter:Meter)->Result<Value,String>{
    let mut events=state["journal"].as_array().ok_or("missing driver journal")?.clone();
    let intent=events.pop().ok_or("missing driver model intent")?;
    if intent["phase"]!="model_intent"||!intent["transcript"].is_array(){
        return Err("not an undispatched driver model boundary".into());
    }
    Ok(json!({"phase":"suspended_driver","journal":events,"transcript":intent["transcript"]}))
}
