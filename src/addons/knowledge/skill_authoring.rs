//! Scoped authored skill packages. SQLite is authoritative; SKILL.md is an
//! atomic, portable mirror. Mirror failures are explicit and retryable.
use crate::{engine::{memory::{self,MemoryScope},tools::ToolContext},state::AppState};
use serde_json::{json,Value};
use std::path::{Path,PathBuf};
use sha2::{Digest,Sha256};

/// Reuse APP's actual skills, without replacing a user's existing version.
pub fn install_builtins(state:&AppState)->Result<(),String>{
    let scope=MemoryScope::for_session(&state.store,"builtin-owner",None);
    for (name,description,instructions) in [
        ("distill-spec","프로젝트 대화 정제 · 현재 유효한 요구·결정·미정 사항을 하나의 MD로 정리",include_str!("builtin-distill-spec.md")),
        ("skill-creator","성공한 작업과 사용자 교정에서 재사용할 스킬을 생성·수정",include_str!("builtin-skill-creator.md")),
    ] {
        let exists=state.store.all(crate::kinds::agent::SKILL).iter().any(|r|r["name"]==name&&memory::visible(r,&scope));
        if !exists {
            author(state,&scope,&json!({"action":"create","name":name,"description":description,"instructions":instructions}),false)?;
        }
    }
    Ok(())
}

fn directory(state:&AppState,scope:&MemoryScope,name:&str)->Result<PathBuf,String>{
    if name.is_empty() || name.chars().count()>80 || !name.chars().all(|c|c.is_alphanumeric()||c=='-'||c=='_') {
        return Err("스킬 이름에는 문자·숫자·하이픈·밑줄만 사용하세요.".into());
    }
    let root=state.config.data_dir.join("skills");
    let owner=memory::stable_id(&[&scope.partition_key,scope.agent_id.as_deref().unwrap_or("default")]);
    Ok(root.join(owner).join(name))
}
fn create_safe_dir(path:&Path)->Result<(),String>{
    // Reject symlinks in every component, including the existing data root.
    let mut current=PathBuf::new();
    for part in path.components(){
        current.push(part.as_os_str());
        match std::fs::symlink_metadata(&current){
            Ok(meta) if meta.file_type().is_symlink()=>return Err("스킬 저장 경로에 심볼릭 링크가 있습니다.".into()),
            Ok(meta) if !meta.is_dir()=>return Err("스킬 저장 경로가 폴더가 아닙니다.".into()),
            Ok(_)=>{},
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>std::fs::create_dir(&current).map_err(|e|e.to_string())?,
            Err(e)=>return Err(e.to_string()),
        }
    }
    Ok(())
}
pub fn mirror(state:&AppState,scope:&MemoryScope,record:&Value)->Result<String,String>{
    let name=record["name"].as_str().ok_or("스킬 이름 누락")?;
    let dir=directory(state,scope,name)?;
    create_safe_dir(&dir)?;
    let target=dir.join("SKILL.md");
    if std::fs::symlink_metadata(&target).is_ok_and(|m|m.file_type().is_symlink()){return Err("SKILL.md가 심볼릭 링크입니다.".into());}
    let temp=dir.join(format!(".SKILL-{}.tmp",uuid::Uuid::new_v4()));
    let text=format!("---\nname: {}\ndescription: {}\n---\n\n{}\n",name,
        serde_json::to_string(record["description"].as_str().unwrap_or("")).unwrap_or_default(),
        record["instructions"].as_str().unwrap_or(""));
    std::fs::write(&temp,text).map_err(|e|e.to_string())?;
    if let Err(e)=std::fs::rename(&temp,&target){let _=std::fs::remove_file(&temp);return Err(e.to_string());}
    Ok(target.to_string_lossy().into_owned())
}
pub fn author(state:&AppState,scope:&MemoryScope,args:&Value,agent:bool)->Result<Value,String>{
    let action=args["action"].as_str().unwrap_or("list");
    if action=="list" {
        let query=args["query"].as_str().unwrap_or("").to_lowercase();
        return Ok(json!({"items":state.store.all(crate::kinds::agent::SKILL).into_iter()
            .filter(|r|memory::visible(r,scope) && r["name"].as_str().unwrap_or("").to_lowercase().contains(&query)).collect::<Vec<_>>()}));
    }
    let name=args["name"].as_str().unwrap_or("");
    let id=if let Some(id)=args["id"].as_str(){id.to_string()}else{
        format!("authored-skill-{}",memory::stable_id(&[&scope.partition_key,scope.agent_id.as_deref().unwrap_or("default"),name]))
    };
    let old=state.store.get(crate::kinds::agent::SKILL,&id);
    if let Some(r)=&old {
        if r["partitionKey"].as_str()!=Some(scope.partition_key.as_str()) || r["agentId"].as_str()!=scope.agent_id.as_deref() || r["source"]!="authored" {
            return Err("다른 범위 또는 가져온 스킬은 이 경로로 덮어쓸 수 없습니다.".into());
        }
    }
    if action=="history" {
        let mut versions=state.store.all("skill_revision").into_iter().filter(|r|r["skillId"]==id).collect::<Vec<_>>();
        versions.sort_by_key(|r|std::cmp::Reverse(r["revision"].as_u64().unwrap_or(0)));
        return Ok(json!({"versions":versions}));
    }
    if action=="sync" {
        let r=old.ok_or("스킬이 없습니다.")?;
        return Ok(json!({"id":id,"file":mirror(state,scope,&r)?,"mirrored":true}));
    }
    if !matches!(action,"create"|"update"|"restore"){return Err("지원하지 않는 스킬 작성 작업입니다.".into());}
    if action=="create" && old.is_some(){return Err("같은 스킬이 있습니다. skill_view로 읽고 update하세요.".into());}
    if action!="create" && old.is_none(){return Err("수정할 스킬이 없습니다.".into());}
    if agent && action=="restore"{return Err("복구는 스킬 관리 화면에서 실행하세요.".into());}
    let restored;
    let body=if action=="restore"{
        restored=state.store.get("skill_revision",&format!("{id}:{}",args["version"].as_u64().ok_or("버전 누락")?)).ok_or("버전이 없습니다.")?;
        &restored
    }else{args};
    let name=old.as_ref().and_then(|r|r["name"].as_str()).unwrap_or(name);
    let dir=directory(state,scope,name)?;
    let instructions=body["instructions"].as_str().ok_or("instructions가 필요합니다.")?;
    let description=body["description"].as_str().ok_or("사용 조건을 설명하는 description이 필요합니다.")?;
    if instructions.trim().is_empty() || instructions.chars().count()>32000 || description.trim().is_empty() || description.chars().count()>500
        || memory::contains_secret(instructions) || memory::contains_secret(description){return Err("비밀값 없이 설명 1~500자, 절차 1~32,000자로 작성하세요.".into());}
    let evidence=if agent {Some(crate::addons::notebook::source(state,scope,args["evidenceQuote"].as_str().unwrap_or(""))?)}else{None};
    let expected=args["expectedRevision"].as_u64().unwrap_or(0);
    let saved=state.store.mutate_record(crate::kinds::agent::SKILL,&id,json!({"id":id,"revision":0}),|r|{
        if r["revision"].as_u64().unwrap_or(0)!=expected{return Err("스킬이 변경됐습니다. 최신 버전을 읽고 다시 수정하세요.".into());}
        let rev=expected+1;
        if r["instructions"].as_str()==Some(instructions)&&r["description"].as_str()==Some(description){return Err("변경 내용이 없습니다.".into());}
        *r=json!({"id":id,"name":name,"description":description,"instructions":instructions,"revision":rev,
            "enabled":true,"status":"active","source":"authored","scope":"agent","agentId":scope.agent_id,
            "partitionKey":scope.partition_key,"sessionId":scope.session_id,"path":dir,
            "verification":"user_instruction_not_execution_proof","sourceMessageId":evidence.as_ref().map(|m|m["id"].clone()),
            "evidenceQuote":args["evidenceQuote"],"updatedAt":chrono::Utc::now().to_rfc3339()});
        let mut history=r.clone();history["id"]=json!(format!("{id}:{rev}"));history["skillId"]=json!(id);
        Ok(vec![("skill_revision".into(),history)])
    })?;
    state.bus.record(crate::kinds::agent::SKILL,&saved);
    let mirrored=mirror(state,scope,&saved);
    let file_sha=mirrored.as_ref().ok().and_then(|file|std::fs::read(file).ok()).map(|bytes|format!("{:x}",Sha256::digest(bytes)));
    Ok(json!({"saved":true,"id":id,"revision":saved["revision"],"enabled":true,"skill":saved,
        "mirrored":mirrored.is_ok(),"file":mirrored.as_ref().ok(),"fileSha256":file_sha,"mirrorError":mirrored.err()}))
}
pub async fn tool(ctx:&ToolContext<'_>,args:&Value)->Result<Value,String>{
    let scope=MemoryScope::for_session(ctx.store,ctx.session_id,ctx.agent_id);
    if matches!(args["action"].as_str(),Some("list"|"create"|"update"|"history"|"sync")){
        return author(ctx.state,&scope,args,true);
    }
    if let Some(id)=args["id"].as_str(){
        let r=ctx.store.get(crate::kinds::agent::SKILL,id).ok_or("스킬이 없습니다.")?;
        if !memory::visible(&r,&scope){return Err("스킬 접근 범위가 다릅니다.".into());}
    }
    crate::engine::skills::manage(ctx.state,args).await
}
pub async fn api(axum::extract::State(state):axum::extract::State<AppState>,axum::Json(args):axum::Json<Value>)
    ->Result<axum::Json<Value>,(axum::http::StatusCode,axum::Json<Value>)>{
    crate::addons::notebook::document_scope(&state,&args).and_then(|scope|author(&state,&scope,&args,false))
        .map(axum::Json).map_err(|e|(axum::http::StatusCode::BAD_REQUEST,axum::Json(json!({"error":e}))))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authored_skill_updates_same_package_and_preserves_history(){
        let state=crate::addons::notebook::tests::fixture();
        let scope=MemoryScope::for_session(&state.store,"s",None);
        let a=author(&state,&scope,&json!({"action":"create","name":"nivvu-report","description":"NIVVU 보고서 작성","instructions":"요구사항을 읽고 보고서를 작성한다."}),false).unwrap();
        assert_eq!(a["mirrored"],true);
        let file=a["file"].as_str().unwrap();
        let mut edit=json!({"action":"update","id":a["id"],"expectedRevision":1,"description":"NIVVU 보고서 작성","instructions":"요구사항을 읽고 보고서를 작성한 뒤 날짜와 출처를 검증한다."});
        let b=author(&state,&scope,&edit,false).unwrap();
        assert_eq!(a["id"],b["id"]);assert_eq!(b["revision"],2);
        assert_eq!(std::fs::read_to_string(file).unwrap().matches("검증").count(),1);
        assert!(author(&state,&scope,&edit,false).is_err());
        let foreign=MemoryScope::for_session(&state.store,"s",Some("other"));
        assert!(author(&state,&foreign,&edit,false).is_err());
        edit["action"]=json!("restore");edit["version"]=json!(1);edit["expectedRevision"]=json!(2);
        author(&state,&scope,&edit,false).unwrap();
        assert!(!std::fs::read_to_string(file).unwrap().contains("검증"));
        assert_eq!(state.store.count(crate::kinds::agent::SKILL),1);
        assert_eq!(state.store.count("skill_revision"),3);
    }
    #[test]
    fn builtin_import_preserves_owner_edits_on_next_start(){
        let state=crate::addons::notebook::tests::fixture();install_builtins(&state).unwrap();
        let scope=MemoryScope::for_session(&state.store,"s",None);
        let skill=state.store.all(crate::kinds::agent::SKILL).into_iter().find(|r|r["name"]=="distill-spec").unwrap();
        author(&state,&scope,&json!({"action":"update","id":skill["id"],"description":"사용자 수정","instructions":"원문 근거와 현재 결정을 대조한다.","expectedRevision":1}),false).unwrap();
        install_builtins(&state).unwrap();
        assert_eq!(state.store.count(crate::kinds::agent::SKILL),2);
        assert_eq!(state.store.get(crate::kinds::agent::SKILL,skill["id"].as_str().unwrap()).unwrap()["description"],"사용자 수정");
    }
    #[cfg(unix)]
    #[test]
    fn skill_mirror_rejects_symlink_before_touching_target(){
        let state=crate::addons::notebook::tests::fixture();let scope=MemoryScope::for_session(&state.store,"s",None);
        let dir=directory(&state,&scope,"unsafe").unwrap();
        std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&state.config.workspace,&dir).unwrap();
        assert!(mirror(&state,&scope,&json!({"name":"unsafe","description":"test","instructions":"test"})).is_err());
        assert!(!state.config.workspace.join("SKILL.md").exists());
    }
}
