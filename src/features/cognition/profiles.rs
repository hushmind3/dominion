//! Model-independent Pi execution identity and admission of old UI profile values.
//! This module is metadata validation ONLY; it does not select a Rust agent loop.
use serde_json::{json,Value};
pub const DEFAULT:&str="pi-sdk-1.7.0-v1";
pub const FOCUSED:&str="focused-v1"; // Imported 2026 profile alias; executes Pi.
const LEGACY_STANDARD:&str="standard-v1";
pub const REVISION:&str="pi-sdk-1.7.0";
#[derive(Clone,Copy,Debug)]
pub struct Selected{pub id:&'static str,pub revision:&'static str}
impl Selected{pub fn binding(self)->Value{json!({"format":1,"id":self.id,"revision":self.revision})}}
pub fn supported(id:&str)->bool {matches!(id,DEFAULT|FOCUSED|LEGACY_STANDARD)}
pub fn select(id:&str)->Result<Selected,String>{
    if !supported(id){return Err(format!("Unsupported agent execution runtime: {id}"));}
    Ok(Selected{id:DEFAULT,revision:REVISION})
}
pub fn for_job(job:&Value)->Result<Selected,String>{
    let requested=match job.pointer("/input/algorithmId"){
        None|Some(Value::Null)=>DEFAULT,
        Some(Value::String(id))=>id.as_str(),
        _=>return Err("Algorithm ID must be a string".into()),
    };
    let selected=select(requested)?;
    if !job["nativeAlgorithm"].is_null()&&job["nativeAlgorithm"]["id"]!=selected.id{
        return Err("Old Rust algorithm checkpoint cannot resume under Pi; review required".into());
    }
    Ok(selected)
}
#[cfg(test)] mod tests{
    use super::*;
    #[test] fn old_profile_values_are_aliases_for_the_same_pi_runtime(){
        assert!(supported(DEFAULT)&&supported(FOCUSED)&&supported(LEGACY_STANDARD));
        assert!(!supported("unknown-agent"));
        assert_eq!(select(FOCUSED).unwrap().id,DEFAULT);
        assert_eq!(select(LEGACY_STANDARD).unwrap().id,DEFAULT);
    }
    #[test] fn old_loop_checkpoint_cannot_be_passed_off_as_pi(){
        let old=json!({"input":{"algorithmId":"standard-v1"},
            "nativeAlgorithm":{"id":"standard-v1"}});
        assert!(for_job(&old).is_err());
        let new=json!({"input":{"algorithmId":"focused-v1"},
            "nativeAlgorithm":{"id":"pi-sdk-1.7.0-v1"}});
        assert_eq!(for_job(&new).unwrap().id,DEFAULT);
    }
}
