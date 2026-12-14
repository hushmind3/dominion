//! Validate model-authored team plans against an owner-authorized roster.
//! This does not launch workers, reserve budgets or approve remote execution.
//!
//! Every step must carry a complete brief (goal, output format, tool
//! guidance, boundaries, termination condition, budget) and the attribute
//! tags the orchestration gate decides on. A step with an empty brief field
//! is refused at validation, before any worker starts.
use crate::orchestration::{Brief, StepTags};
use serde_json::Value;
use std::collections::HashSet;
#[derive(Clone,Debug)]
pub struct Step{ pub id:String, pub agent:String, pub profile:String, pub prompt:String,
    pub depends:Vec<String>, pub external:Option<String>, pub remote:bool,
    pub tags:StepTags, pub brief:Brief }

fn brief_of(item:&Value,step_id:&str,prompt:&str)->Result<Brief,String>{
    let raw=&item["brief"];
    if !raw.is_object(){
        return Err(format!(
            "단계 {step_id}에 브리프가 없습니다. goal·outputFormat·toolGuidance·boundaries·termination·budget을 모두 적으십시오."));
    }
    let text=|key:&str|raw[key].as_str().unwrap_or("").to_string();
    let budget=&raw["budget"];
    let brief=Brief{
        goal:{let goal=text("goal");if goal.trim().is_empty(){prompt.to_string()}else{goal}},
        output_format:text("outputFormat"),
        tool_guidance:text("toolGuidance"),
        boundaries:text("boundaries"),
        termination:text("termination"),
        budget_tokens:budget["tokens"].as_u64().unwrap_or(0),
        budget_seconds:budget["seconds"].as_u64().unwrap_or(0),
        budget_tool_calls:budget["toolCalls"].as_u64().unwrap_or(0),
    };
    brief.validate(step_id)?;
    Ok(brief)
}

fn tags_of(item:&Value,step_id:&str,profile:&str,depends:&[String])->Result<StepTags,String>{
    let bool_field=|key:&str|->Result<Option<bool>,String>{
        match item.get(key){
            None|Some(Value::Null)=>Ok(None),
            Some(value)=>value.as_bool().map(Some)
                .ok_or_else(||format!("단계 {step_id}의 {key}는 boolean이어야 합니다.")),
        }
    };
    // A research step that waits on another research step is a reasoning
    // chain; an implementation step waiting on research is not. The planner
    // can always declare the truth explicitly.
    let sequential=bool_field("sequential")?
        .unwrap_or(profile=="general"&&!depends.is_empty());
    let independent=bool_field("independent")?.unwrap_or(!sequential);
    let verifiable=bool_field("verifiable")?
        .unwrap_or(matches!(profile,"inspection"|"verification"));
    let tool_count=match item.get("toolCount"){
        None|Some(Value::Null)=>match profile{
            "implementation"=>15,"verification"=>5,_=>10},
        Some(value)=>value.as_u64().filter(|count|*count<=200)
            .ok_or_else(||format!("단계 {step_id}의 toolCount는 0~200 정수여야 합니다."))? as u32,
    };
    let writes=match item.get("writes"){
        None|Some(Value::Null)=>{
            // Undeclared write targets conflict with every other writer:
            // the single-writer rule cannot be checked against silence.
            if profile=="implementation"{vec!["*".to_string()]}else{vec![]}
        }
        Some(value)=>{
            let rows=value.as_array()
                .ok_or_else(||format!("단계 {step_id}의 writes는 문자열 배열이어야 합니다."))?;
            let mut writes=Vec::new();
            for row in rows{
                let target=row.as_str().filter(|target|!target.trim().is_empty()&&target.len()<=300)
                    .ok_or_else(||format!("단계 {step_id}의 writes 항목이 비었거나 너무 깁니다."))?;
                writes.push(target.to_string());
            }
            writes
        }
    };
    // Shared-interface declaration (round 13 ParallACT gate): steps
    // coupled through an interface must name it and the agreed contract.
    let shared_interfaces=match item.get("sharedInterfaces"){
        None|Some(Value::Null)=>Vec::new(),
        Some(value)=>{
            let rows=value.as_array()
                .ok_or_else(||format!("단계 {step_id}의 sharedInterfaces는 문자열 배열이어야 합니다."))?;
            let mut names=Vec::new();
            for row in rows{
                let name=row.as_str().filter(|name|!name.trim().is_empty()&&name.len()<=200)
                    .ok_or_else(||format!("단계 {step_id}의 sharedInterfaces 항목이 비었거나 너무 깁니다."))?;
                names.push(name.to_string());
            }
            names
        }
    };
    let interface_contract=match item.get("interfaceContract"){
        None|Some(Value::Null)=>String::new(),
        Some(value)=>value.as_str().filter(|text|text.len()<=200)
            .ok_or_else(||format!("단계 {step_id}의 interfaceContract는 문자열이어야 합니다."))?
            .to_string(),
    };
    Ok(StepTags{id:step_id.into(),independent,sequential,verifiable,tool_count,writes,shared_interfaces,interface_contract})
}

pub fn validate(plan:&Value,roster:&[Value])->Result<Vec<Step>,String>{
    let rows=plan["steps"].as_array().ok_or("steps 배열이 없습니다.")?;
    if rows.is_empty()||rows.len()>8||roster.is_empty(){return Err("팀 계획은 1~8단계와 실제 Worker가 필요합니다.".into());}
    let mut steps=Vec::<Step>::new();
    let mut keys=HashSet::<String>::new();
    for (i,item) in rows.iter().enumerate(){
        let id=item["id"].as_str().ok_or("단계 ID가 없습니다.")?;
        if id.is_empty()||id.len()>40||!id.bytes().all(|ch|
            ch.is_ascii_alphanumeric()||matches!(ch,b'-'|b'_'))||!keys.insert(id.into()){
            return Err("단계 ID가 중복되었거나 유효하지 않습니다.".into());
        }
        let profile=item["profile"].as_str().unwrap_or("general");
        if !matches!(profile,"general"|"inspection"|"implementation"|"verification"){
            return Err("지원하지 않는 Worker 역할입니다.".into());
        }
        let prompt=item["prompt"].as_str().filter(|s|!s.trim().is_empty()&&s.len()<=3000)
            .ok_or("Worker의 구체적인 작업과 검증 조건을 3000바이트 이하로 적으세요.")?;
        let agent=match item["agentId"].as_str(){
            Some(id) if !id.is_empty() => {
                if !roster.iter().any(|a|a["id"]==id){return Err("팀 외부 에이전트 지정이 거부되었습니다.".into());}
                id.to_string()
            }
            _=>roster[i%roster.len()]["id"].as_str().unwrap_or("").to_string()
        };
        let raw=item["dependsOn"].as_array();
        if raw.is_none()&&!item["dependsOn"].is_null(){return Err("dependsOn은 배열이어야 합니다.".into());}
        let mut depends=Vec::new();
        for previous in raw.map(Vec::as_slice).unwrap_or(&[]){
            let id=previous.as_str().ok_or("선행 단계 ID가 문자열이 아닙니다.")?;
            if depends.contains(&id.to_string())||!steps.iter().any(|step|step.id==id){
                return Err("단계가 미래, 중복, 순환 의존성을 참조했습니다.".into());
            }
            depends.push(id.to_string());
        }
        if depends.len()>4{return Err("단계당 의존성은 최대 4개입니다.".into());}
        let external=item["externalRuntime"].as_str().map(str::to_string);
        if external.as_deref().is_some_and(|id|
            profile!="inspection"||!matches!(id,"codex"|"claude"|"qwen"|"codex-app-server"|"qwen-acp")){
            return Err("외부 Agent는 격리된 inspection 역할에서만 실행합니다.".into());
        }
        if item.get("remoteWorker").is_some_and(|v|!v.is_boolean()){
            return Err("remoteWorker must be boolean".into());
        }
        let remote=item["remoteWorker"]==true;
        if remote&&(profile!="general"||external.is_some()){
            return Err("remote SDK worker supports general research only".into());
        }
        let brief=brief_of(item,id,prompt)?;
        let tags=tags_of(item,id,profile,&depends)?;
        steps.push(Step{id:id.into(),agent,profile:profile.into(),prompt:prompt.into(),
            depends,external,remote,tags,brief});
    }
    // An implementation step is verifiable when a verification step checks
    // it, even if the planner did not tag it.
    let verified:HashSet<String>=steps.iter()
        .filter(|step|step.profile=="verification")
        .flat_map(|step|step.depends.iter().cloned()).collect();
    for step in &mut steps{
        if verified.contains(&step.id){step.tags.verifiable=true;}
    }
    for step in steps.iter().filter(|step|step.profile=="implementation"){
        let reviewers:Vec<&Step>=steps.iter()
            .filter(|later|later.profile=="verification"&&later.depends.contains(&step.id))
            .collect();
        if reviewers.is_empty(){
            return Err(format!("구현 단계 {}에 연결된 독립 검증 단계가 없습니다.",step.id));
        }
        // Clean-context review: the producer never grades its own work.
        if reviewers.iter().all(|reviewer|reviewer.agent==step.agent){
            return Err(format!(
                "구현 단계 {}의 검증은 다른 에이전트가 맡아야 합니다(자기 검수 금지).",step.id));
        }
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
 use super::*;
 use serde_json::json;
 fn brief()->Value{json!({"outputFormat":"evidence list","toolGuidance":"read tools",
  "boundaries":"stay in scope","termination":"acceptance met",
  "budget":{"tokens":20000,"seconds":600,"toolCalls":30}})}
 #[test]
 fn team_plan_requires_a_verifier_and_rejects_foreign_agent() {
  let roster=vec![json!({"id":"a"}),json!({"id":"b"})];
  let mut plan=json!({"steps":[{"id":"write","agentId":"a","profile":"implementation",
   "prompt":"make a file","writes":["src/a.rs"],"brief":brief()}]});
  assert!(validate(&plan,&roster).is_err());
  plan["steps"].as_array_mut().unwrap().push(json!({"id":"verify","agentId":"b",
   "profile":"verification","prompt":"verify file","dependsOn":["write"],"brief":brief()}));
  let steps=validate(&plan,&roster).unwrap();
  assert_eq!(steps.len(),2);
  assert!(steps[0].tags.verifiable,"verification dependent makes it verifiable");
  plan["steps"][1]["agentId"]=json!("foreign");
  assert!(validate(&plan,&roster).is_err());
 }
 #[test]
 fn missing_or_empty_brief_refuses_the_step() {
  let roster=vec![json!({"id":"a"})];
  let plan=json!({"steps":[{"id":"read","agentId":"a","profile":"general","prompt":"look"}]});
  assert!(validate(&plan,&roster).unwrap_err().contains("브리프"));
  let mut empty=brief();empty["termination"]=json!("");
  let plan=json!({"steps":[{"id":"read","agentId":"a","profile":"general",
   "prompt":"look","brief":empty}]});
  assert!(validate(&plan,&roster).unwrap_err().contains("종료 조건"));
 }
 #[test]
 fn self_review_and_undeclared_writes_are_caught() {
  let roster=vec![json!({"id":"a"}),json!({"id":"b"})];
  let plan=json!({"steps":[
   {"id":"write","agentId":"a","profile":"implementation","prompt":"x","brief":brief()},
   {"id":"verify","agentId":"a","profile":"verification","prompt":"y",
    "dependsOn":["write"],"brief":brief()}]});
  assert!(validate(&plan,&roster).unwrap_err().contains("자기 검수"));
  let plan=json!({"steps":[
   {"id":"w1","agentId":"a","profile":"implementation","prompt":"x","brief":brief()},
   {"id":"v1","agentId":"b","profile":"verification","prompt":"y",
    "dependsOn":["w1"],"brief":brief()},
   {"id":"w2","agentId":"b","profile":"implementation","prompt":"x","brief":brief()},
   {"id":"v2","agentId":"a","profile":"verification","prompt":"y",
    "dependsOn":["w2"],"brief":brief()}]});
  let steps=validate(&plan,&roster).unwrap();
  assert_eq!(steps[0].tags.writes,vec!["*".to_string()]);
  let tags:Vec<StepTags>=steps.iter().map(|step|step.tags.clone()).collect();
  assert!(crate::orchestration::check_write_ownership(&tags).is_err(),
   "two undeclared writers conflict");
 }
}
