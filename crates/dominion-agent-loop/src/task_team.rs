//! Pure bounded task dependency and exclusive-write planner.
//! No provider, tool, approval, database or runtime authority lives here.
use serde_json::Value;
use std::collections::{BTreeSet,HashMap};

#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Schedule {
    pub waves:Vec<Vec<usize>>,
    pub has_dependencies:bool,
    pub has_writers:bool,
}
impl Schedule {
    pub fn ordered(&self)->Vec<usize>{
        self.waves.iter().flatten().copied().collect()
    }
    pub fn requires_serial(&self)->bool{
        self.has_dependencies || self.has_writers
    }
}
/// A narrow, statically-provable exception for independent nested program
/// branches. The ordinary Team scheduler remains conservative: top-level
/// writes and delegates are still exclusive barriers.
///
/// Concurrent children may contain only literal inert shell observations,
/// deterministic local single-file mutations, and control flow over already
/// resolved ProgramIR values. Every branch must mutate a disjoint explicit
/// relative path. Any dynamic/unknown tool, external effect, workspace read,
/// dependency, or ambiguous path fails closed to the existing serial waves.
/// The host's workspace-wide writer lease still serializes actual writes.
pub fn independent_nested_writers(nodes:&[Value])->bool{
    fn access(node:&Value,paths:&mut BTreeSet<String>,has_write:&mut bool)->bool{
        if node.get("dependsOn").is_some()
            && node["dependsOn"].as_array().is_none_or(|a|!a.is_empty()){
            return false;
        }
        match node["type"].as_str().unwrap_or(""){
            "observe"|"verify"=>true,
            "call_tool"=>{
                let tool=node["tool"].as_str().unwrap_or("");
                match tool{
                    "shell_exec"|"terminal_exec"=>
                        dominion_agent_kernel::scheduling::inert_shell_command(&node["inputs"]),
                    "workspace_write"|"workspace_replace"|"workspace_replace_range"=>{
                        let Some(raw)=node["inputs"]["path"].as_str() else{return false};
                        let path=std::path::Path::new(raw);
                        // Treat platform-specific separators, whitespace normalization,
                        // and Windows aliases as ambiguous, even when the planner
                        // currently runs on Unix. The host may normalize paths later.
                        if raw.is_empty() || raw.trim()!=raw || raw.contains('\\')
                            || raw.contains(':') || path.is_absolute() {return false;}
                        let mut parts=Vec::new();
                        for part in path.components(){
                            match part{
                                std::path::Component::Normal(name)=>{
                                    let name=name.to_string_lossy();
                                    // Restrict the optimization to unambiguous portable
                                    // names. Unicode normalization and Windows trailing
                                    // dots/spaces can alias otherwise distinct strings.
                                    if !name.is_ascii() || name.ends_with('.') || name.ends_with(' ')
                                        || name.chars().any(|c|c.is_control()||matches!(c,'<'|'>'|'"'|'|'|'?'|'*')){
                                        return false;
                                    }
                                    parts.push(name.to_ascii_lowercase());
                                },
                                std::path::Component::CurDir=>{},
                                _=>return false,
                            }
                        }
                        if parts.is_empty(){return false;}
                        *has_write=true;
                        paths.insert(parts.join("/"));
                        true
                    },
                    _=>false,
                }
            },
            "sequence"=>{
                node["nodes"].as_array().is_some_and(|items|
                    !items.is_empty() && items.iter().all(|item|
                        access(item,paths,has_write)))
            },
            "branch"=>{
                node["then"].as_array().is_some_and(|items|
                    items.iter().all(|item|access(item,paths,has_write)))
                && node["else"].as_array().is_some_and(|items|
                    items.iter().all(|item|access(item,paths,has_write)))
            },
            "loop"=>{
                let count=node["maxIterations"].as_u64().unwrap_or(0);
                (1..=16).contains(&count) && node["body"].as_array()
                    .is_some_and(|items|!items.is_empty() &&
                        items.iter().all(|item|access(item,paths,has_write)))
            },
            _=>false,
        }
    }
    if nodes.len()<2 || nodes.len()>16 {return false;}
    let mut all_paths=BTreeSet::new();
    for child in nodes{
        if !matches!(child["type"].as_str(),Some("sequence"|"branch")){
            return false;
        }
        let mut paths=BTreeSet::new();
        let mut has_write=false;
        if !access(child,&mut paths,&mut has_write) || !has_write {
            return false;
        }
        // A file and a descendant of that file cannot both be valid
        // independent mutation targets, even if their literal strings differ.
        if paths.iter().any(|path|all_paths.iter().any(|other:&String|
            path==other || path.strip_prefix(other.as_str()).is_some_and(|tail|tail.starts_with('/'))
                || other.strip_prefix(path.as_str()).is_some_and(|tail|tail.starts_with('/')))){
            return false;
        }
        all_paths.extend(paths);
    }
    true
}
fn writes(node:&Value)->bool{
    match node["type"].as_str().unwrap_or(""){
        "delegate"|"model_decision"|"loop"=>true,
        // Native Chat and SDK use the exact same allowlist. Do not
        // accidentally classify a custom read-like tool as effect-free.
        "call_tool"=>!node["tool"].as_str()
            .is_some_and(dominion_agent_kernel::scheduling::safe_to_overlap),
        "observe"|"verify"=>false,
        "sequence"|"parallel"=>node["nodes"].as_array()
            .is_none_or(|xs|xs.iter().any(writes)),
        "branch"=>node["then"].as_array()
            .is_none_or(|xs|xs.iter().any(writes))
            ||node["else"].as_array().is_none_or(|xs|xs.iter().any(writes)),
        _=>true,
    }
}
/// Dependency IDs are resolved within one team wave. Unknown or cyclic edges
/// fail before any tool is admitted. A writer/delegate receives an exclusive
/// wave; a model-supplied readOnly label never grants concurrency.
pub fn schedule(nodes:&[Value])->Result<Schedule,String>{
    if nodes.is_empty()||nodes.len()>64{return Err("team requires 1..64 nodes".into());}
    let mut ids=HashMap::<&str,usize>::new();
    for (i,n) in nodes.iter().enumerate(){
        if let Some(id)=n["id"].as_str().filter(|s|!s.is_empty()){
            if ids.insert(id,i).is_some(){return Err(format!("duplicate node: {id}"));}
        }
    }
    let mut deps=vec![BTreeSet::<usize>::new();nodes.len()];
    let mut has_dependencies=false;
    for (i,n) in nodes.iter().enumerate(){
        if n.get("dependsOn").is_some() && !n["dependsOn"].is_array(){
            return Err(format!("node {i}: dependsOn must be an array"));
        }
        if let Some(raw)=n["dependsOn"].as_array(){
            if raw.len()>64{return Err("too many dependencies".into());}
            for item in raw{
                let id=item.as_str().filter(|s|!s.is_empty())
                    .ok_or("team dependency must be a node ID")?;
                let d=*ids.get(id).ok_or_else(||format!("unknown dependency: {id}"))?;
                if d==i{return Err("self dependency".into());}
                deps[i].insert(d);
                has_dependencies=true;
            }
        }
    }
    let has_writers=nodes.iter().any(writes);
    // A writer is a barrier in the ORIGINAL model/program order. Without
    // these edges a later read could jump ahead of a prior write and observe
    // stale state, even if both happen to be topologically ready.
    for (i,node) in nodes.iter().enumerate(){
        if writes(node){
            for previous in 0..i{deps[i].insert(previous);}
            for next in i+1..nodes.len(){deps[next].insert(i);}
        }
    }
    let mut done=BTreeSet::new();
    let mut waves=Vec::new();
    while done.len()<nodes.len(){
        let ready=(0..nodes.len()).filter(|i|!done.contains(i)
            &&deps[*i].iter().all(|d|done.contains(d))).collect::<Vec<_>>();
        if ready.is_empty(){return Err("cyclic team dependencies".into());}
        let wave=if writes(&nodes[ready[0]]){vec![ready[0]]}
            else{ready.into_iter().filter(|i|!writes(&nodes[*i])).collect()};
        for i in &wave{done.insert(*i);}
        waves.push(wave);
    }
    Ok(Schedule{waves,has_dependencies,has_writers})
}
#[cfg(test)]
mod tests{
    use super::*;
    use serde_json::json;
    #[test]
    fn independent_reads_are_concurrent_and_writer_depends_on_all_previous_reads(){
        let plan=vec![
            json!({"id":"a","type":"call_tool","tool":"file_read"}),
            json!({"id":"b","type":"call_tool","tool":"workspace_read"}),
            json!({"id":"c","type":"delegate","dependsOn":["a","b"]}),
            json!({"id":"d","type":"call_tool","tool":"workspace_write","dependsOn":["c"]}),
        ];
        assert_eq!(schedule(&plan).unwrap().waves,vec![vec![0,1],vec![2],vec![3]]);
        assert!(schedule(&plan).unwrap().requires_serial());
    }
    #[test]
    fn earlier_writer_barrier_prevents_a_later_ready_read_from_leapfrogging(){
        let list=vec![
            json!({"id":"read_a","type":"call_tool","tool":"workspace_read"}),
            json!({"id":"write","type":"call_tool","tool":"workspace_write"}),
            json!({"id":"read_b","type":"call_tool","tool":"workspace_read"}),
            json!({"id":"read_c","type":"call_tool","tool":"file_read"}),
        ];
        assert_eq!(schedule(&list).unwrap().waves,
            vec![vec![0],vec![1],vec![2,3]]);
        let backwards=vec![
            json!({"id":"write","type":"delegate","dependsOn":["later"]}),
            json!({"id":"later","type":"call_tool","tool":"file_read"}),
        ];
        assert!(schedule(&backwards).unwrap_err().contains("cyclic"));
        assert!(!dominion_agent_kernel::scheduling::safe_to_overlap("mcp__other__read"));
    }
    #[test]
    fn disjoint_nested_program_branches_can_overlap_without_write_conflicts(){
        let a=json!({"id":"s1","type":"sequence","nodes":[
            {"type":"call_tool","tool":"shell_exec","inputs":{"command":"sleep 2.0"}},
            {"type":"branch","then":[{"type":"call_tool","tool":"workspace_write",
                "inputs":{"path":"a.txt","content":"A"}}],"else":[{"type":"call_tool",
                "tool":"workspace_write","inputs":{"path":"a-alt.txt","content":"A"}}]}
        ]});
        let b=json!({"id":"s2","type":"sequence","nodes":[
            {"type":"call_tool","tool":"shell_exec","inputs":{"command":"sleep 2.0"}},
            {"type":"loop","maxIterations":1,"body":[{"type":"call_tool",
                "tool":"workspace_write","inputs":{"path":"b.txt","content":"B"}}]}
        ]});
        assert!(independent_nested_writers(&[a.clone(),b.clone()]));
        assert!(schedule(&[a.clone(),b.clone()]).unwrap().requires_serial(),
            "ordinary Team admission must stay conservative");
        let mut same=b.clone();
        same["nodes"][1]["body"][0]["inputs"]["path"]=json!("a.txt");
        assert!(!independent_nested_writers(&[a.clone(),same]));
        let mut dynamic=b.clone();
        dynamic["nodes"][0]["inputs"]["command"]=json!("sleep 2; rm -rf .");
        assert!(!independent_nested_writers(&[a.clone(),dynamic]));
        let mut escaped=b.clone();
        escaped["nodes"][1]["body"][0]["inputs"]["path"]=json!("../a.txt");
        assert!(!independent_nested_writers(&[a.clone(),escaped]));
        let mut unknown=b.clone();
        unknown["nodes"][0]["tool"]=json!("mcp__arbitrary__read");
        assert!(!independent_nested_writers(&[a.clone(),unknown]));
        let mut dependent=b;
        dependent["dependsOn"]=json!(["s1"]);
        assert!(!independent_nested_writers(&[a,dependent]));
    }
    #[test]
    fn nested_parallel_writers_reject_portable_path_aliases_and_ancestors(){
        let node=|path:&str|json!({"type":"sequence","nodes":[
            {"type":"call_tool","tool":"workspace_write","inputs":{"path":path,"content":"x"}}
        ]});
        for (a,b) in [
            ("dir/a.txt","dir\\a.txt"),("dir/a.txt","dir/a.txt "),
            ("Dir/A.txt","dir/a.txt"),("dir","dir/a.txt"),
            ("dir/a.txt","dir"),("a.txt","a.txt."),("a.txt","C:a.txt"),
            ("a.txt","é.txt"),
        ]{
            assert!(!independent_nested_writers(&[node(a),node(b)]),"{a} / {b}");
        }
        assert!(independent_nested_writers(&[node("dir/a.txt"),node("dir/b.txt")]));
        assert!(independent_nested_writers(&[node("dir"),node("directory/a.txt")]));
    }

    #[test]
    fn cycle_unknown_and_custom_mcp_mutations_fail_closed(){
        assert!(schedule(&[json!({"id":"a","dependsOn":["missing"]})]).is_err());
        assert!(schedule(&[
            json!({"id":"a","dependsOn":["b"]}),
            json!({"id":"b","dependsOn":["a"]}),
        ]).unwrap_err().contains("cyclic"));
        assert_eq!(schedule(&[
            json!({"id":"a","type":"call_tool","tool":"mcp__unknown__read"}),
            json!({"id":"b","type":"delegate"}),
        ]).unwrap().waves,vec![vec![0],vec![1]]);
    }
}
