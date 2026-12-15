use super::*;
use crate::{config::Config,db::Store,vault::Vault};
fn setup()->(AppState,std::path::PathBuf){
    let dir=std::env::temp_dir().join(format!("dominion-fallback-boundary-{}",uuid::Uuid::new_v4()));
    let cfg=Config{port:0,data_dir:dir.clone(),web_dir:dir.join("web"),workspace:dir.clone()};
    let state=AppState::new(cfg.clone(),Store::open(&cfg.db_path()).unwrap(),Vault::open(&cfg.key_path()));
    (state,dir)
}
#[tokio::test]
async fn keyless_local_failure_does_not_export_to_remote_or_credentialed_api(){
    let (state,dir)=setup();
    for (id,url,model) in [
        ("local","http://127.0.0.1:1234/v1","offline"),
        ("another-local","http://127.0.0.1:4321/v1","local"),
        ("remote-free","https://free.example/v1","free"),
        ("remote-keyed","https://paid.example/v1","paid"),
    ]{
        state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":id,"name":id,"baseUrl":url,
            "model":model,"enabled":true,"toolMode":"native"})).unwrap();
    }
    state.save_secret("provider:remote-keyed","secret");
    // The UI can mark a public URL as local for GPU concurrency, but this
    // cannot bypass the actual destination boundary.
    let mut disguised=state.store.get(crate::kinds::provider::PROVIDER,"remote-free").unwrap();
    disguised["local"]=json!(true);
    state.store.put(crate::kinds::provider::PROVIDER,&disguised).unwrap();
    let request=TurnRequest::from_value(&json!({"input":"private note",
        "providerId":"local","toolsEnabled":false})).unwrap();
    let primary=select_provider(&state,&request,&json!({"id":"session"})).unwrap();
    let candidates=fallback_candidates(&state,&primary,&request,&[],&[]).await;
    assert_eq!(candidates.iter().map(|candidate|candidate.id.as_str())
        .collect::<Vec<_>>(),vec!["another-local"]);
    let mut origin=state.store.get(crate::kinds::provider::PROVIDER,"local").unwrap();
    origin["allowRemoteFallback"]=json!(true);
    state.store.put(crate::kinds::provider::PROVIDER,&origin).unwrap();
    let remote=fallback_candidates(&state,&primary,&request,&[],&[]).await;
    assert!(remote.iter().any(|candidate|candidate.id=="remote-free"));
    assert!(!remote.iter().any(|candidate|candidate.id=="remote-keyed"));
    origin["allowCredentialedFallback"]=json!(true);
    state.store.put(crate::kinds::provider::PROVIDER,&origin).unwrap();
    let authorized=fallback_candidates(&state,&primary,&request,&[],&[]).await;
    assert!(authorized.iter().any(|candidate|candidate.id=="remote-keyed"));
    let _=std::fs::remove_dir_all(dir);
}
#[tokio::test]
async fn device_relay_turn_never_substitutes_a_hosted_model(){
    let (state,dir)=setup();
    for (id,url,model) in [
        ("pc-device","https://dominion-cloud.dominion-hushmind.workers.dev/v1","device/ab12cd34ef56/Qwen4-35B-A3B"),
        ("cloud-free","https://free.example/v1","free"),
        ("another-device","https://dominion-cloud.dominion-hushmind.workers.dev/v1","device/99887766/the-other-pc"),
    ]{
        state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":id,"name":id,"baseUrl":url,
            "model":model,"enabled":true,"local":false,"toolMode":"native"})).unwrap();
    }
    state.save_secret("provider:pc-device","session");
    state.save_secret("provider:cloud-free","key");
    let request=TurnRequest::from_value(&json!({"input":"hello",
        "providerId":"pc-device","toolsEnabled":false})).unwrap();
    let primary=select_provider(&state,&request,&json!({"id":"session"})).unwrap();
    assert!(is_device_relay_model(&primary.model));
    let candidates=fallback_candidates(&state,&primary,&request,&[],&[]).await;
    assert!(candidates.is_empty(),
        "a device relay miss must surface its own error, not a hosted model");
    let _=std::fs::remove_dir_all(dir);
}
#[test]
fn only_device_prefixed_models_count_as_relays(){
    assert!(is_device_relay_model("device/ab12cd34ef56/qwen"));
    assert!(is_device_relay_model(" DEVICE/ab12cd34ef56/qwen "));
    assert!(!is_device_relay_model("@cf/meta/llama-3.1-8b-instruct-fast"));
    assert!(!is_device_relay_model("devicelike/model"));
    assert!(!is_device_relay_model(""));
}
