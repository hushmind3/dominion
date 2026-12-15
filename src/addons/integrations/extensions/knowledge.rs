//! Optional long-term memory and reusable skill knowledge. Core session
//! messages and the execution journal are intentionally not routed here.
use super::{enabled,Extension};
use crate::{engine::memory,state::AppState};
use serde_json::Value;

pub fn memory_context(
    state:&AppState,session_id:&str,agent_id:Option<&str>,
    query:&str,execution_id:Option<&str>,
)->(Option<String>,Vec<Value>){
    if !enabled(state,session_id,agent_id,Extension::Memory){
        return (None,Vec::new());
    }
    let scope=memory::MemoryScope::for_session(&state.store,session_id,agent_id);
    memory::context_block_with_manifest_at(state,&scope,query,execution_id)
}

pub fn memories_for_room(
    state:&AppState,session_id:&str,agent_id:Option<&str>,query:&str,limit:usize
)->Vec<Value>{
    if !enabled(state,session_id,agent_id,Extension::Memory){
        return Vec::new();
    }
    let scope=memory::MemoryScope::for_session(&state.store,session_id,agent_id);
    memory::retrieve(&state.store,&scope,query,limit)
}

pub fn visible_skills(state:&AppState,session_id:&str,agent_id:Option<&str>)->Vec<Value>{
    if !enabled(state,session_id,agent_id,Extension::Skills){
        return Vec::new();
    }
    let scope=memory::MemoryScope::for_session(&state.store,session_id,agent_id);
    state.store.all(crate::kinds::agent::SKILL).into_iter().filter(|record|
        record["enabled"]!=false && record["status"]!="draft"
            && memory::visible(record,&scope)
            // Legacy/external skills enabled before the precondition
            // gate (or changed since review) stay out of context until
            // the owner re-reviews; owner-authored skills pass.
            && crate::engine::skill_manifest::record_blockers(record,true).is_empty()
    ).collect()
}
pub fn has_visible_skills(state:&AppState,session_id:&str,agent_id:Option<&str>)->bool{
    // Operator builtins auto-load by score; they alone must not force a
    // skill_view schema into every tool turn.
    visible_skills(state,session_id,agent_id).iter().any(|s| s["source"] != "operator")
}

/// Loop13 skill auto-execution: the harness, not the model, picks the good
/// skill for this request and loads its instructions. Manual `skill_view`
/// hunting is the fallback for weak matches only. Scoring is deterministic
/// (no model call): name hits weigh most, then description, then body;
/// a skill term appearing inside the query also counts, which is what makes
/// Korean particle-attached requests ("영상편집해줘") match "영상 편집".
/// Promotion evidence and measured quality break ties toward proven skills.
pub const SKILL_AUTO_THRESHOLD: i64 = 4;
pub const SKILL_AUTO_MAX: usize = 2;
pub const SKILL_AUTO_CHAR_BUDGET: usize = 6_000;

fn skill_terms(text:&str)->Vec<String>{
    const STOP:&[&str]=&["the","and","for","with","this","that","해줘","해주세요","좀","것","수","있는","하는","위한","사용","작업"];
    let mut seen=std::collections::HashSet::new();
    text.to_lowercase().split(|ch:char|!ch.is_alphanumeric())
        .filter(|term|term.chars().count()>=2&&!STOP.contains(term))
        .filter(|term|seen.insert(term.to_string()))
        .map(str::to_string).collect()
}

pub fn skill_match_score(skill:&Value,query:&str)->i64{
    let query_lower=query.to_lowercase();
    let query_terms=skill_terms(query);
    if query_terms.is_empty(){return 0;}
    let name=skill["name"].as_str().unwrap_or("").to_lowercase();
    let description=skill["description"].as_str().unwrap_or("").to_lowercase();
    let instructions=skill["instructions"].as_str().unwrap_or("").to_lowercase();
    let mut score=0i64;
    let mut body_hits=0i64;
    for term in &query_terms {
        if name.contains(term.as_str()){score+=3;}
        if description.contains(term.as_str()){score+=2;}
        if instructions.contains(term.as_str()){body_hits+=1;}
    }
    score+=body_hits.min(3);
    // Reverse direction: skill vocabulary inside a particle-attached query.
    for term in skill_terms(&format!("{name} {description}")) {
        if query_lower.contains(&term)&&!query_terms.contains(&term){score+=2;}
    }
    if (!name.is_empty()&&query_lower.contains(&name))
        ||(!description.is_empty()&&query_lower.contains(&description)){score+=4;}
    // Proven skills win ties: promotion gate passed, or measured success.
    if skill["promotedAt"].is_string()||skill["status"]=="promoted"{score+=1;}
    if skill["successRate"].as_f64().is_some_and(|rate|rate>=0.8)
        &&skill["useCount"].as_u64().is_some_and(|uses|uses>=3){score+=1;}
    score
}

/// Ranked auto-apply set: score at/above threshold, best first, at most
/// `SKILL_AUTO_MAX`. Weak matches stay index-only for `skill_view`.
pub fn auto_skills(skills:Vec<Value>,query:&str)->Vec<(Value,i64)>{
    let mut scored=skills.into_iter()
        .map(|skill|{let score=skill_match_score(&skill,query);(skill,score)})
        .filter(|(_,score)|*score>=SKILL_AUTO_THRESHOLD)
        .collect::<Vec<_>>();
    scored.sort_by(|a,b|b.1.cmp(&a.1)
        .then_with(||a.0["id"].as_str().cmp(&b.0["id"].as_str())));
    scored.truncate(SKILL_AUTO_MAX);
    scored
}
/// Optional post-turn learning and correction processing. An ordinary
/// completed Rust turn must not enqueue memory jobs or reflection when the
/// memory extension is disabled at any scope. Stored transcript is unchanged.
pub fn after_turn(
    state:&AppState,request:&crate::engine::chat::TurnRequest,
    session_id:&str,execution_id:&str,result:&Result<Option<Value>,String>,
){
    if !enabled(state,session_id,request.agent_id.as_deref(),Extension::Memory){
        return;
    }
    if request.auto_learning {
        let successful=state.store.get(crate::kinds::execution::EXECUTION,execution_id).is_some_and(|execution|
            execution["taskOutcome"]=="succeeded" ||
            (execution["taskOutcome"]=="answered_unverified"
                && execution["acceptanceText"].is_null())
        );
        if successful && matches!(result,Ok(Some(_))) {
            crate::engine::learning::enqueue_for_agent_through(
                state,session_id,request.agent_id.as_deref(),
                request.provider_id.as_deref().unwrap_or(""),
                request.model.as_deref().unwrap_or(""),
                result.as_ref().ok().and_then(|message|message.as_ref())
                    .and_then(|message|message["id"].as_str()),
            );
        }
    }
    if let Some(correction)=crate::engine::reflect::correction_to_reflect(
        state,session_id,&request.input){
        crate::engine::reflect::enqueue(
            state,session_id,&correction,request.agent_id.as_deref(),
            request.provider_id.as_deref().unwrap_or(""),
            request.model.as_deref().unwrap_or(""),
        );
    }
}

pub fn record_context_use(state:&AppState,session_id:&str,agent_id:Option<&str>,items:&[Value]){
    if enabled(state,session_id,agent_id,Extension::Memory){
        memory::record_context_use(&state.store,items);
    }
}

#[cfg(test)]
mod skill_auto_tests{
    use super::*;
    use serde_json::json;
    fn skill(id:&str,name:&str,description:&str)->Value{
        json!({"id":id,"name":name,"description":description,
            "instructions":"step one","enabled":true,"status":"active"})
    }
    #[test]
    fn strong_match_auto_applies_weak_match_stays_index_only(){
        let video=skill("v","Video editor","Render a video clip");
        assert!(skill_match_score(&video,"Render a video clip")>=SKILL_AUTO_THRESHOLD);
        assert!(skill_match_score(&video,"안녕")<SKILL_AUTO_THRESHOLD);
        let specialist=skill("s","Specialist","Inspect specialized project data");
        assert!(skill_match_score(&specialist,"inspect")<SKILL_AUTO_THRESHOLD,
            "one common word must not preload a whole skill");
        let picked=auto_skills(vec![specialist,video],"Render a video clip");
        assert_eq!(picked.len(),1);
        assert_eq!(picked[0].0["id"],"v");
    }
    #[test]
    fn korean_particle_attached_request_matches_skill_vocabulary(){
        let korean=skill("k","영상 편집","영상 편집과 자막 렌더링");
        let picked=auto_skills(vec![korean],"영상편집해줘");
        assert_eq!(picked.len(),1,"score {}",picked.first().map(|p|p.1).unwrap_or(0));
    }
    #[test]
    fn proven_skill_wins_and_auto_set_is_capped(){
        let mut proven=skill("p","Video editor","Render a video clip");
        proven["promotedAt"]=json!("2026-12-14T00:00:00Z");
        let plain=skill("a","Video editor","Render a video clip");
        let third=skill("z","Video editor","Render a video clip");
        let picked=auto_skills(vec![plain,third,proven],"Render a video clip");
        assert_eq!(picked.len(),SKILL_AUTO_MAX);
        assert_eq!(picked[0].0["id"],"p");
    }
}
