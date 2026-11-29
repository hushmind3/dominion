//! External SDK apps use a grant-scoped, tool-free turn on the durable job worker.
use super::*;

#[test]
fn sdk_app_scoped_chat_charges_once_and_replays_the_durable_job(){
    let _serial=serial();
    let (port,requests)=scripted_provider(|_|vec![json!({"choices":[{"message":{"role":"assistant","content":"Scoped reply"},"finish_reason":"stop"}]})]);
    let app=TestApp::new(port,"native");
    let registered=app.post("/api/extensions/apps",&json!({
        "schemaVersion":1,"id":"sdk-app","name":"SDK app","version":"1.0.0","description":"e2e"
    }));
    assert_eq!(registered["enabled"],false);
    app.post("/api/extensions/apps/sdk-app/state",&json!({"enabled":true}));
    let provider=app.get("/api/providers").as_array().unwrap()[0].clone();
    let grant=app.post("/api/extensions/apps/sdk-app/grant",&json!({
        "providerId":provider["id"],"model":provider["model"],"tokenBudget":2048,"maxRuns":2
    }));
    let token=grant["token"].as_str().unwrap();
    assert_eq!(grant["grant"]["remainingRuns"],2);
    let path=format!("{}/api/extensions/apps/sdk-app/runs",app.base);
    let submit=||app.client.post(&path).header("x-dominion-extension-token",token)
        .json(&json!({"instruction":"Answer in one short sentence.","idempotencyKey":"retry-1"}))
        .send().unwrap().error_for_status().unwrap().json::<Value>().unwrap();
    let started=submit();
    let replay=submit();
    assert_eq!(started["id"],replay["id"]);
    assert_eq!(app.get("/api/extensions/apps/sdk-app/grant")["remainingRuns"],1);
    let run=format!("/api/extensions/apps/sdk-app/runs/{}",started["id"].as_str().unwrap());
    let deadline=Instant::now()+Duration::from_secs(20);
    loop{
        let current=app.client.get(format!("{}{}",app.base,run))
            .header("x-dominion-extension-token",token).send().unwrap()
            .error_for_status().unwrap().json::<Value>().unwrap();
        if current["status"]=="completed"{
            assert_eq!(current["answer"],"Scoped reply");
            break;
        }
        assert!(matches!(current["status"].as_str(),Some("queued"|"running")),"{current}");
        assert!(Instant::now()<deadline,"{current}");
        std::thread::sleep(Duration::from_millis(40));
    }
    let seen=requests.lock().unwrap();
    assert!(seen.iter().any(|request|request["messages"].as_array().is_some_and(|messages|
        messages.iter().any(|message|message["content"].as_str().is_some_and(|content|content.contains("Answer in one short sentence."))))),"{seen:?}");
    assert_eq!(app.get("/api/extensions/apps/sdk-app/history").as_array().unwrap().len(),1);
}
