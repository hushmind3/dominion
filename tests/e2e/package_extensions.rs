//! Exercise the real local extension package HTTP route, version/review gates,
//! global policy and tool visibility. No cloud provider or public registry.
use super::*;
use base64::Engine as _;

#[test]
fn local_package_http_lifecycle_requires_review_and_obeys_global_policy(){
    let _serial=serial();
    // A child Node process is run by the package-manager library tests;
    // this suite verifies that the real HTTP product exposes the same gates.
    let app=TestApp::new(start_mock_provider(),"native");
    let script=b"let input='';for await(const c of process.stdin)input+=c;const r=JSON.parse(input);console.log(JSON.stringify({protocol:r.protocol,id:r.id,ok:true,result:r.arguments}));";
    let sha=format!("{:x}",Sha256::digest(script));
    let manifest=json!({
        "sdkVersion":1,"id":"httpfixture","name":"HTTP Fixture","version":"1.0.0",
        "description":"Revision-reviewed local extension",
        "runtime":"node","artifact":{"url":"https://example.invalid/echo.mjs","sha256":sha},
        "tools":[{"name":"echo","description":"Echo owner text","parameters":{"type":"object","properties":{"text":{"type":"string"}}}}]
    });
    let bundle=json!({"bundleVersion":1,"manifest":manifest,
        "artifactBase64":base64::engine::general_purpose::STANDARD.encode(script),
        "confirmed":true});
    let endpoint=format!("{}/api/extensions/import",app.base);
    let denied=app.client.post(&endpoint).json(&json!({
        "bundleVersion":1,"manifest":manifest,
        "artifactBase64":bundle["artifactBase64"],"confirmed":false
    })).send().unwrap();
    assert_eq!(denied.status(),reqwest::StatusCode::BAD_REQUEST);
    let foreign=app.client.post(&endpoint).header("Origin","https://foreign.example.test")
        .json(&bundle).send().unwrap();
    assert_eq!(foreign.status(),reqwest::StatusCode::FORBIDDEN);
    let row=app.post("/api/extensions/import",&bundle);
    assert_eq!(row["enabled"],false);
    let revision=row["revision"].as_str().expect("installed revision");
    let qualified=format!("ext__httpfixture__echo__{revision}");
    assert_eq!(app.get("/api/extensions").as_array().unwrap().len(),1);
    assert_eq!(app.get("/api/extensions/httpfixture/status")["integrityOk"],true);
    let tools=app.get("/api/tools");
    assert!(!tools.as_array().unwrap().iter().any(|tool|tool["name"]==qualified));

    let enable=format!("{}/api/extensions/httpfixture/enable",app.base);
    let stale=app.client.post(&enable).json(&json!({
        "enabled":true,"confirmed":true,"expectedRevision":"obsolete"
    })).send().unwrap();
    assert_eq!(stale.status(),reqwest::StatusCode::BAD_REQUEST);
    let no_consent=app.client.post(&enable).json(&json!({
        "enabled":true,"expectedRevision":revision
    })).send().unwrap();
    assert_eq!(no_consent.status(),reqwest::StatusCode::BAD_REQUEST);
    assert_eq!(app.post("/api/extensions/httpfixture/enable",&json!({
        "enabled":true,"confirmed":true,"expectedRevision":revision
    }))["enabled"],true);
    let tools=app.get("/api/tools");
    assert!(tools.as_array().unwrap().iter().any(|tool|
        tool["name"]==qualified&&tool["source"]=="external"&&tool["approval"]==true));

    app.post("/api/extensions/runtime",&json!({"packages":false}));
    let denied_tools=app.get("/api/tools");
    assert!(!denied_tools.as_array().unwrap().iter().any(|tool|tool["name"]==qualified),
        "Turning off packages must revoke discovery even for installed enabled revisions");
    app.post("/api/extensions/runtime",&json!({"packages":true}));
    assert!(app.get("/api/tools").as_array().unwrap().iter().any(|tool|tool["name"]==qualified));
    assert_eq!(app.post("/api/extensions/httpfixture/enable",&json!({"enabled":false}))["enabled"],false);
    assert!(!app.get("/api/tools").as_array().unwrap().iter().any(|tool|tool["name"]==qualified));
    let removed=app.client.delete(format!("{}/api/extensions/httpfixture",app.base))
        .send().unwrap().error_for_status().unwrap().json::<Value>().unwrap();
    assert_eq!(removed["removed"],true);
    assert!(app.get("/api/extensions").as_array().unwrap().is_empty());
}
