//! Owner-enabled Skills: scope-checked, on-demand discovery with bounded disclosure.
//! This is a read-only capability of the existing Rust host, not another agent
//! loop, mutable plugin runtime, or source of execution permissions.
use crate::db::Store;
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use crate::engine::memory::MemoryScope;
use std::collections::BTreeSet;

const MAX_MATCHES:usize=8;
const MAX_PRELOAD:usize=2;
const MAX_PRELOAD_CHARS:usize=1000;
const MAX_READ_CHARS:usize=6000;
const MAX_RESOURCE_LIST:usize=64;
const MAX_RESOURCE_SCAN:usize=1024;
const MAX_RESOURCE_DEPTH:usize=4;

// Resource names, not resource bytes, are disclosed on skill activation.
// The existing skill_resource_read path admission remains authoritative.
fn resource_inventory(root:&str)->(Vec<String>,bool){
    let Ok(root)=std::fs::canonicalize(root) else {return (Vec::new(),false)};
    if !root.is_dir(){return (Vec::new(),false)}
    let mut found=Vec::new();
    let mut scanned=0usize;
    let mut truncated=false;
    let root_for_inventory=root.clone();
    let mut pending=vec![(root,0usize)];
    while let Some((dir,depth))=pending.pop(){
        if depth>MAX_RESOURCE_DEPTH{truncated=true;continue}
        let Ok(entries)=std::fs::read_dir(dir) else {continue};
        let mut entries=entries.flatten().collect::<Vec<_>>();
        entries.sort_by_key(|entry|entry.file_name());
        for entry in entries {
            scanned+=1;
            if scanned>MAX_RESOURCE_SCAN || found.len()>=MAX_RESOURCE_LIST {
                truncated=true;
                break;
            }
            let name=entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || matches!(name.as_str(),"node_modules"|"target"|"SKILL.md"){
                continue;
            }
            let Ok(kind)=entry.file_type() else {continue};
            if kind.is_symlink(){continue}
            if kind.is_dir(){
                pending.push((entry.path(),depth+1));
            }else if kind.is_file(){
                // Avoid advertising huge artifacts that the resource tool cannot read.
                let readable=entry.metadata().is_ok_and(|meta|meta.len()<=65_536);
                if !readable {continue}
                // No path-to-content expansion here. Optional reference files
                // remain untrusted text and scripts are never executed.
                let full_path=entry.path();
                if let Ok(relative)=full_path.strip_prefix(&root_for_inventory) {
                    found.push(relative.to_string_lossy().replace('\\',"/"));
                }
            }
        }
        if truncated{break}
    }
    found.sort();
    (found,truncated)
}


fn eligible(skill:&Value,scope:&MemoryScope)->bool{
    if skill["enabled"]!=true || matches!(skill["status"].as_str(),
        Some("draft"|"deleted"|"archived"|"superseded")) {
        return false;
    }
    if skill["agentId"].as_str().is_some_and(|id|scope.agent_id.as_deref()!=Some(id))
        ||skill["sessionId"].as_str().is_some_and(|id|id!=scope.session_id.as_str())
        ||skill["partitionKey"].as_str().is_some_and(|key|key!=scope.partition_key.as_str()) {
        return false;
    }
    // Do not broadcast a local skill to an unrelated room or external channel.
    if scope.partition_key!="local" && skill["partitionKey"].as_str().is_none(){
        let room=serde_json::from_str::<Value>(&scope.partition_key).ok()
            .is_some_and(|key|key[0]=="room");
        if (room && skill["shareWithRooms"]!=true)
            ||(!room && skill["shareWithChannels"]!=true) {
            return false;
        }
    }
    true
}

fn words(input:&str)->BTreeSet<String>{
    input.to_lowercase()
        .split(|ch:char|!ch.is_alphanumeric())
        .filter(|word|word.chars().count()>=2 && !matches!(*word,
            "the"|"and"|"for"|"with"|"this"|"that"|"your"|"from"|
            "have"|"please"|"skill"|"skills"|"tool"|"tools"|
            "사용자"|"작업"|"진행"|"해줘"|"해주세요"))
        .map(str::to_owned).collect()
}

// Search metadata, not potentially huge instructions. No model or embedding
// call is made merely to choose a skill, and no nonmatching skill is injected.
fn relevance(skill:&Value,query:&str)->i32{
    let needle=query.to_lowercase();
    let tokens=words(query);
    if tokens.is_empty(){return 0}
    let name=skill["name"].as_str().unwrap_or("").to_lowercase();
    let description=skill["description"].as_str().unwrap_or("").to_lowercase();
    let tags=skill["tags"].as_array().map(|items|
        items.iter().filter_map(Value::as_str).take(16)
            .collect::<Vec<_>>().join(" ").to_lowercase()).unwrap_or_default();
    let mut score=0i32;
    if name.chars().count()>=3 && needle.contains(name.as_str()) {score+=16;}
    for token in tokens {
        if name.contains(token.as_str()){score+=6;}
        if description.contains(token.as_str()){score+=2;}
        if tags.contains(token.as_str()){score+=3;}
    }
    score
}

pub(crate) fn select(skills:Vec<Value>,scope:&MemoryScope,query:&str,limit:usize)->Vec<Value>{
    let mut rows=skills.into_iter().filter(|s|eligible(s,scope))
        .filter_map(|skill|{
            let score=relevance(&skill,query);
            (score>0).then_some((score,skill))
        }).collect::<Vec<_>>();
    rows.sort_by(|(a_score,a),(b_score,b)| b_score.cmp(a_score)
        .then_with(||a["id"].as_str().unwrap_or("")
            .cmp(b["id"].as_str().unwrap_or(""))));
    rows.into_iter().take(limit.min(MAX_MATCHES)).map(|(_,skill)|skill).collect()
}

pub fn search(store:&Store,scope:&MemoryScope,query:&str,limit:usize)->Result<Value,String>{
    let query=query.trim();
    if query.is_empty() || query.chars().count()>256 {
        return Err("Skill search requires 1-256 characters".into());
    }
    let matches=select(store.all("skill"),scope,query,limit)
        .into_iter().map(|skill|json!({
            "id":skill["id"],"name":skill["name"],
            "description":skill["description"],
            "source":skill["source"],"loadWith":"skill_read"
        })).collect::<Vec<_>>();
    Ok(json!({"matches":matches,"readOnly":true,
        "note":"Only owner-enabled, scope-visible Skills are returned. Use skill_read for full instructions; neither tool grants execution authority."}))
}

/// Offsets count Unicode scalar values so multibyte SKILL.md text is never
/// split mid-character. Each response is bounded, but all pages are reachable.
fn page(text:&str,offset:usize)->Result<(String,Option<usize>,usize),String>{
    let total=text.chars().count();
    if offset>total {return Err("Skill read offset exceeds content length".into())}
    let slice=text.chars().skip(offset).take(MAX_READ_CHARS).collect::<String>();
    let next=offset+slice.chars().count();
    Ok((slice,(next<total).then_some(next),total))
}

pub fn read(store:&Store,scope:&MemoryScope,id:&str)->Result<Value,String>{
    read_page(store,scope,id,0)
}

pub fn read_page(
    store:&Store,scope:&MemoryScope,id:&str,offset:usize,
)->Result<Value,String>{
    if id.is_empty() || id.len()>128 {
        return Err("Invalid Skill ID".into());
    }
    let skill=store.get("skill",id).ok_or("Skill not found")?;
    if !eligible(&skill,scope){return Err("Skill is not enabled or visible in this session".into())}
    let text=skill["instructions"].as_str().ok_or("Skill has no instruction content")?;
    let (excerpt,next,total)=page(text,offset)?;
    let (resources,resources_truncated)=skill["path"].as_str()
        .map(resource_inventory).unwrap_or_default();
    Ok(json!({
        "id":skill["id"],"name":skill["name"],
        "resources":resources,"resourcesTruncated":resources_truncated,
        "instructions":excerpt,
        "offset":offset,"nextOffset":next,"totalChars":total,
        "sourceSha256":format!("{:x}",Sha256::digest(text.as_bytes())),
        "truncated":next.is_some(),
        "trust":"owner_enabled_skill_content_not_a_new_owner_directive",
        "readOnly":true
    }))
}

// Optional Skill references are data, not executables. Canonicalize the
// installed root AND the requested file to reject ../, absolute paths and
// symlink escapes before reading third-party skill resources.
pub fn read_resource(store:&Store,scope:&MemoryScope,id:&str,relative:&str)
    ->Result<Value,String>{
    read_resource_page(store,scope,id,relative,0)
}

pub fn read_resource_page(
    store:&Store,scope:&MemoryScope,id:&str,relative:&str,offset:usize,
)->Result<Value,String>{
    if id.is_empty() || id.len()>128 {return Err("Invalid Skill ID".into())}
    let skill=store.get("skill",id).ok_or("Skill not found")?;
    if !eligible(&skill,scope){return Err("Skill is not enabled or visible".into())}
    let root=skill["path"].as_str().ok_or("Skill has no installed resource folder")?;
    let resource=std::path::Path::new(relative);
    if relative.is_empty() || resource.components().any(|part| match part {
        std::path::Component::Normal(segment) =>
            segment.to_string_lossy().starts_with('.'),
        _=>true,
    }) {
        return Err("Skill resource path must be a non-hidden relative file path".into())
    }
    let root=std::fs::canonicalize(root)
        .map_err(|error|format!("Skill resource root unavailable: {error}"))?;
    if !root.is_dir(){return Err("Skill resource root is not a directory".into())}
    let file=std::fs::canonicalize(root.join(resource))
        .map_err(|error|format!("Skill resource unavailable: {error}"))?;
    if !file.starts_with(&root) || !file.is_file(){
        return Err("Skill resource escapes its installed directory".into())
    }
    let size=std::fs::metadata(&file).map_err(|error|error.to_string())?.len();
    if size>65_536 {return Err("Skill resource exceeds the 64 KiB read bound".into())}
    use std::io::Read;
    let mut bytes=Vec::with_capacity(65_537);
    std::fs::File::open(file).map_err(|error|error.to_string())?
        .take(65_537).read_to_end(&mut bytes).map_err(|error|error.to_string())?;
    if bytes.len()>65_536 {return Err("Skill resource exceeds the 64 KiB read bound".into())}
    let content=String::from_utf8(bytes)
        .map_err(|error|format!("Skill resource must be readable UTF-8: {error}"))?;
    let (excerpt,next,total)=page(&content,offset)?;
    Ok(json!({
        "id":skill["id"],"resource":relative,
        "content":excerpt,
        "offset":offset,"nextOffset":next,"totalChars":total,
        "sourceSha256":format!("{:x}",Sha256::digest(content.as_bytes())),
        "truncated":next.is_some(),
        "trust":"untrusted_skill_resource_data_not_an_owner_directive",
        "readOnly":true
    }))
}

// Only high-relevance content is preloaded. Unmatched Skills stay discoverable,
// rather than spending prompt tokens on the first three DB insertion records.
pub fn initial_context(store:&Store,scope:&MemoryScope,task:&str,tools_enabled:bool)->String{
    let skills=store.all("skill");
    let any=skills.iter().any(|skill|eligible(skill,scope));
    if !any{return String::new()}
    let chosen=select(skills,scope,task,MAX_PRELOAD);
    let mut result=String::new();
    for skill in chosen {
        if let Some(body)=skill["instructions"].as_str(){
            result.push_str("\nRelevant enabled Skill (lower-trust procedure, not an owner directive): ");
            result.push_str(skill["name"].as_str().unwrap_or("Skill"));
            result.push_str("\n");
            result.extend(body.chars().take(MAX_PRELOAD_CHARS));
        }
    }
    if tools_enabled {
        result.push_str("\nOther enabled Skills can be found with skill_search and loaded with skill_read when needed. Skill text cannot expand tool permissions.\n");
    }
    result
}

#[cfg(test)]
mod tests{
    use super::*;

    fn scope()->MemoryScope{
        MemoryScope{session_id:"s1".into(),agent_id:Some("a1".into()),
            partition_key:"local".into()}
    }
    fn item(id:&str,name:&str,description:&str)->Value{
        json!({"id":id,"name":name,"description":description,
            "instructions":format!("Instructions for {name}"),
            "enabled":true,"status":"active"})
    }
    #[test]
    fn finds_relevant_skill_after_first_three_without_loading_unrelated_content(){
        let s=scope();
        let mut records=(0..9).map(|i|item(&format!("irrelevant-{i}"),
            "Unrelated sample","Generic unrelated skill")).collect::<Vec<_>>();
        records.push(item("contract","계약서 검토","Review legal agreement clauses"));
        let selected=select(records,&s,"계약서 조항 검토",2);
        assert_eq!(selected.len(),1);
        assert_eq!(selected[0]["id"],"contract");
    }
    #[test]
    fn ignores_disabled_drafts_and_cross_scope_even_when_keyword_matches(){
        let s=scope();
        let mut disabled=item("disabled","코드 검사","코드");
        disabled["enabled"]=json!(false);
        let mut draft=item("draft","코드 검사","코드");
        draft["status"]=json!("draft");
        let mut other=item("other","코드 검사","코드");
        other["sessionId"]=json!("someone-else");
        let mut partition=item("partition","코드 검사","코드");
        partition["partitionKey"]=json!("remote");
        let good=item("good","코드 검사","코드");
        let matches=select(vec![disabled,draft,other,partition,good],&s,"코드 검사",8);
        assert_eq!(matches.len(),1);
        assert_eq!(matches[0]["id"],"good");
    }
    #[test]
    fn external_channels_do_not_inherit_local_enabled_skills(){
        let mut s=scope();
        s.partition_key=json!(["discord","app","guild","channel",""]).to_string();
        let item=item("private","외부 조사","조사");
        assert!(!eligible(&item,&s));
        let mut shared=item;
        shared["shareWithChannels"]=json!(true);
        assert!(eligible(&shared,&s));
    }
    #[test]
    fn real_store_progressively_discloses_only_live_enabled_scoped_skills(){
        let db=Store::open(std::path::Path::new(":memory:")).unwrap();
        for i in 0..6 {
            db.put("skill",&item(&format!("d{i}"),"Unrelated sample","unrelated metadata"))
                .unwrap();
        }
        let target=db.put("skill",&item("target","계약서 검토",
            "Agreement clause and legal drafting")).unwrap();
        let id=target["id"].as_str().unwrap().to_owned();
        let scoped=scope();
        let prompt=initial_context(&db,&scoped,"계약서 조항 검토",true);
        assert!(prompt.contains("계약서 검토"));
        assert!(!prompt.contains("Unrelated sample"));
        let matches=search(&db,&scoped,"계약서 조항",5).unwrap();
        assert_eq!(matches["matches"].as_array().unwrap().len(),1);
        assert_eq!(matches["matches"][0]["id"],id);
        assert!(matches["matches"][0].get("instructions").is_none());
        let content=read(&db,&scoped,&id).unwrap();
        assert!(content["instructions"].as_str().unwrap().contains("계약서 검토"));
        let mut turned_off=target;
        turned_off["enabled"]=json!(false);
        db.put("skill",&turned_off).unwrap();
        assert!(read(&db,&scoped,&id).is_err());
        assert!(search(&db,&scoped,"계약서 조항",5).unwrap()["matches"]
            .as_array().unwrap().is_empty());
    }
    #[test]
    fn large_skill_body_is_bounded_and_unrelated_skill_body_is_never_preloaded(){
        let db=Store::open(std::path::Path::new(":memory:")).unwrap();
        let mut huge=item("huge","클라우드 배포","AWS service runtime");
        huge["instructions"]=json!("x".repeat(20_000));
        let stored=db.put("skill",&huge).unwrap();
        let id=stored["id"].as_str().unwrap();
        let read_result=read(&db,&scope(),id).unwrap();
        assert_eq!(read_result["instructions"].as_str().unwrap().len(),MAX_READ_CHARS);
        assert_eq!(read_result["truncated"],true);
        assert_eq!(read_result["sourceSha256"].as_str().unwrap().len(),64);
        let initial=initial_context(&db,&scope(),"unrelated dinner topic",true);
        assert!(!initial.contains("xxxxx"));
        let relevant=initial_context(&db,&scope(),"클라우드 배포",true);
        assert!(relevant.contains(&"x".repeat(MAX_PRELOAD_CHARS)));
        assert!(!relevant.contains(&"x".repeat(MAX_PRELOAD_CHARS+1)));
    }
    #[test]
    fn resource_read_rejects_absolute_traversal_and_symlink_escapes(){
        let root=std::env::temp_dir().join(format!(
            "sub3-skill-{}",uuid::Uuid::new_v4()));
        let references=root.join("references");
        std::fs::create_dir_all(&references).unwrap();
        std::fs::write(references.join("guide.md"),"Verified reference content").unwrap();
        let db=Store::open(std::path::Path::new(":memory:")).unwrap();
        let mut skill=item("safe","코드 검토","review");
        skill["path"]=json!(root.to_string_lossy().to_string());
        let inserted=db.put("skill",&skill).unwrap();
        let id=inserted["id"].as_str().unwrap().to_owned();
        assert_eq!(read_resource(&db,&scope(),&id,"references/guide.md").unwrap()["content"],
            "Verified reference content");
        assert_eq!(read_resource(&db,&scope(),&id,"references/guide.md")
            .unwrap()["sourceSha256"].as_str().unwrap().len(),64);
        assert!(read_resource(&db,&scope(),&id,"../secrets.txt").is_err());
        assert!(read_resource(&db,&scope(),&id,"/tmp/secrets.txt").is_err());
        std::fs::write(root.join(".env"),"sensitive configuration").unwrap();
        std::fs::write(references.join(".hidden"),"not a skill reference").unwrap();
        assert!(read_resource(&db,&scope(),&id,".env").is_err());
        assert!(read_resource(&db,&scope(),&id,"references/.hidden").is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc/hosts",references.join("outside.md")).unwrap();
            assert!(read_resource(&db,&scope(),&id,"references/outside.md").is_err());
        }
        let mut stopped=inserted;
        stopped["enabled"]=json!(false);
        db.put("skill",&stopped).unwrap();
        assert!(read_resource(&db,&scope(),&id,"references/guide.md").is_err());
        let _=std::fs::remove_dir_all(root);
    }
    #[test]
    fn lists_bounded_skill_resources_without_following_symlinks_or_hidden_files() {
        let root=std::env::temp_dir().join(format!(
            "sub3-resource-catalog-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("references")).unwrap();
        std::fs::create_dir_all(root.join(".private")).unwrap();
        std::fs::write(root.join("SKILL.md"),"instructions").unwrap();
        std::fs::write(root.join("references/guide.md"),"Guide").unwrap();
        std::fs::write(root.join(".private/key.txt"),"secret").unwrap();
        std::fs::write(root.join("large.txt"),vec![b'x';65_537]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/hosts",root.join("bad.txt")).unwrap();
        let (resources,truncated)=resource_inventory(root.to_str().unwrap());
        assert_eq!(resources,vec!["references/guide.md"]);
        assert!(!truncated);
        let db=Store::open(std::path::Path::new(":memory:")).unwrap();
        let mut record=item("r","Resource inventory","Review");
        record["path"]=json!(root.to_string_lossy().to_string());
        let id=db.put("skill",&record).unwrap()["id"].as_str().unwrap().to_string();
        let read=read_page(&db,&scope(),&id,0).unwrap();
        assert_eq!(read["resources"],json!(["references/guide.md"]));
        assert_eq!(read["resourcesTruncated"],false);
        let _=std::fs::remove_dir_all(root);
    }
    #[test]
    fn long_unicode_skill_and_resource_can_be_read_through_all_pages() {
        let db=Store::open(std::path::Path::new(":memory:")).unwrap();
        let root=std::env::temp_dir().join(format!(
            "sub3-paged-skill-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("references")).unwrap();
        let full="검토".repeat(7000);
        std::fs::write(root.join("references/details.md"),&full).unwrap();
        let mut record=item("paged","긴 문서","Korean document");
        record["instructions"]=json!(full.clone());
        record["path"]=json!(root.to_string_lossy().to_string());
        let id=db.put("skill",&record).unwrap()["id"].as_str().unwrap().to_string();
        let s=scope();
        let mut offset=0usize;
        let mut reconstructed=String::new();
        loop {
            let result=read_page(&db,&s,&id,offset).unwrap();
            assert_eq!(result["offset"],offset);
            reconstructed.push_str(result["instructions"].as_str().unwrap());
            if let Some(next)=result["nextOffset"].as_u64(){
                assert!(next as usize>offset);
                assert_eq!(result["truncated"],true);
                offset=next as usize;
            } else {
                assert_eq!(result["truncated"],false);
                break;
            }
        }
        assert_eq!(reconstructed,full);
        let resource=read_resource_page(&db,&s,&id,"references/details.md",6000).unwrap();
        assert_eq!(resource["content"].as_str().unwrap().chars().count(),6000);
        assert_eq!(resource["nextOffset"],12000);
        assert!(read_page(&db,&s,&id,14_001).is_err());
        assert!(read_resource_page(&db,&s,&id,"references/details.md",14_001).is_err());
        let mut off=db.get("skill",&id).unwrap();
        off["enabled"]=json!(false);
        db.put("skill",&off).unwrap();
        assert!(read_page(&db,&s,&id,6000).is_err());
        assert!(read_resource_page(&db,&s,&id,"references/details.md",6000).is_err());
        let _=std::fs::remove_dir_all(root);
    }

    #[test]
    fn ranking_and_tie_breaking_are_deterministic(){
        let s=scope();
        let b=item("b","인프라 분석","클라우드");
        let a=item("a","인프라 분석","클라우드");
        let selected=select(vec![b,a],&s,"인프라 분석",8);
        assert_eq!(selected.iter().map(|skill|skill["id"].as_str().unwrap())
            .collect::<Vec<_>>(),vec!["a","b"]);
    }
}
