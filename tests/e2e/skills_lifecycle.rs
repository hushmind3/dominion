//! Real HTTP integration: discover, import, review, activate, use and revoke
//! a Skill through the same API paths as the React UI. The model endpoint is
//! a local deterministic provider, not an external credential or fake store.
use super::*;

#[test]
fn imported_skill_remains_private_until_approved_and_can_be_revoked() {
    let _serial = serial();
    let (provider_port, requests) = scripted_provider(|_| {
        vec![json!({
            "choices":[{"delta":{"content":"Audit result"},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":100,"completion_tokens":4,"total_tokens":104}
        })]
    });
    let root=temp_root();
    let source=root.join(".agents/skills/contract-audit");
    std::fs::create_dir_all(source.join("references")).unwrap();
    let instruction=format!(
        "---\nname: contract-audit\ndescription: Audit contract requirements\n---\nUSE_THE_VERIFIED_CONTRACT_WORKFLOW\n{}END_OF_SKILL",
        "Review exact clauses. ".repeat(4000),
    );
    assert!(instruction.len()>65_536,"fixture covers long instructions");
    std::fs::write(source.join("SKILL.md"),&instruction).unwrap();
    std::fs::write(source.join("references/checklist.md"),"Confirm the actual clauses.").unwrap();
    let app=TestApp::from_root(provider_port,"native",root.clone(),&[]);

    let catalog=app.get("/api/skill-catalog");
    let entries=catalog["items"].as_array().expect("catalog");
    let listed=entries.iter().find(|row|
        row["name"]=="contract-audit"
            && row["ecosystem"]=="agent-skills"
            && row["source"]=="Agent Skills · 작업공간"
    ).expect("workspace skill found");
    assert_eq!(listed["installed"],false);
    let source_id=listed["id"].as_str().unwrap().to_string();
    let created=app.post("/api/skill-catalog/import",&json!({"id":source_id}));
    assert_eq!(created["enabled"],false);
    assert_eq!(created["status"],"draft");
    assert_eq!(created["instructions"].as_str(),Some(instruction.as_str()));
    let id=created["id"].as_str().expect("installed skill id").to_owned();
    let catalog_after=app.get("/api/skill-catalog");
    let installed=catalog_after["items"].as_array().unwrap().iter().find(|row|
        row["id"].as_str()==Some(source_id.as_str())
    ).unwrap();
    assert_eq!(installed["installed"],true);

    let export=app.client
        .get(format!("{}/api/skills/{}/export",app.base,id))
        .send().unwrap().error_for_status().unwrap();
    assert_eq!(export.headers()[reqwest::header::CONTENT_TYPE],"text/markdown; charset=utf-8");
    assert_eq!(export.text().unwrap(),instruction);

    let send=|input:&str| -> String {
        let session=app.post("/api/sessions",&json!({"title":"Skill real workflow"}));
        app.chat(&json!({
            "sessionId":session["id"],"input":input,
            "toolsEnabled":false,"autoLearning":false
        }))
    };
    assert!(send("audit contract requirements").contains("Audit result"));
    let first=requests.lock().unwrap().last().cloned().expect("first model prompt");
    assert!(!first["messages"].to_string().contains("USE_THE_VERIFIED_CONTRACT_WORKFLOW"),
        "draft skill must not enter live model context");

    let mut approved=created.clone();
    approved["enabled"]=json!(true);
    approved["status"]=json!("approved");
    let saved=app.post("/api/skills",&approved);
    assert_eq!(saved["enabled"],true);
    assert_eq!(saved["status"],"approved");
    assert!(send("audit contract requirements").contains("Audit result"));
    let second=requests.lock().unwrap().last().cloned().expect("approved prompt");
    assert!(second["messages"].to_string().contains("USE_THE_VERIFIED_CONTRACT_WORKFLOW"),
        "approved skill must be available to the live model");

    let mut disabled=saved.clone();
    disabled["enabled"]=json!(false);
    disabled["status"]=json!("draft");
    let revoked=app.post("/api/skills",&disabled);
    assert_eq!(revoked["enabled"],false);
    assert!(send("audit contract requirements").contains("Audit result"));
    let third=requests.lock().unwrap().last().cloned().expect("revoked prompt");
    assert!(!third["messages"].to_string().contains("USE_THE_VERIFIED_CONTRACT_WORKFLOW"),
        "revoked skill must disappear from live model context");
}
