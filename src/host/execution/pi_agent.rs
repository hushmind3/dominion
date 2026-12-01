//! Pi SDK-backed DOMINION job engine. Pi owns model/agent/context loops.
//! Rust owns permissions, approval, durable effects, verification and public run state.
use crate::{engine::{chat,jobs::JobContext,tools},integrations::registry as external};
use dominion_sdk::harness::{Action,Criterion,CriterionKind,Receipt,RunRequest,Snapshot,Status,ToolSpec};
use serde_json::{json,Value};
use std::{collections::HashSet,path::{Path,PathBuf},process::Stdio};
use tokio::{io::{AsyncBufReadExt,AsyncWriteExt,BufReader},process::Command};

const MAX_BRIDGE_LINE:usize=1024*1024;
const PI_PROTOCOL:&str="pi-sdk-1.7.0-v1";
fn bridge_path()->PathBuf{
    std::env::var_os("DOMINION_PI_BRIDGE").map(PathBuf::from)
        .unwrap_or_else(||PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("pi-bridge/runner.mjs"))
}
fn evidence_path(workspace:&Path,raw:&str)->Result<PathBuf,String>{
    let root=std::fs::canonicalize(workspace).map_err(|e|e.to_string())?;
    super::native_evidence::resolve_canonical_workspace_path(&root,raw)
}
fn verify(check:&Criterion,workspace:&Path,receipts:&[Receipt])->Result<bool,String>{
    let file=||evidence_path(workspace,check.path.as_deref().unwrap_or(""));
    match check.kind{
        CriterionKind::FileExists=>Ok(file()?.is_file()),
        CriterionKind::FileAbsent=>Ok(!file()?.exists()),
        CriterionKind::FileContains=>{
            let data=crate::storage::bounded_file::read_bytes(file()?,16*1024*1024)
                .map_err(|e|e.to_string())?;
            Ok(String::from_utf8(data).map_err(|e|e.to_string())?
                .contains(check.contains.as_deref().unwrap_or("")))
        }
        CriterionKind::FileSha256=>{
            use sha2::{Digest,Sha256};
            let bytes=crate::storage::bounded_file::read_bytes(file()?,16*1024*1024)
                .map_err(|e|e.to_string())?;
            Ok(format!("{:x}",Sha256::digest(bytes)).eq_ignore_ascii_case(
                check.contains.as_deref().unwrap_or("")))
        }
        CriterionKind::ToolSucceeded=>Ok(receipts.iter().any(|r|
            r.success&&Some(r.tool.as_str())==check.tool.as_deref())),
    }
}
pub(crate) fn tool_failure(name:&str,result:&Value)->Option<String>{
    if result["isError"]==true||result["success"]==false||result["ok"]==false
        ||result.get("error").is_some_and(|v|!v.is_null()){
        return Some(format!("{name} returned unsuccessful tool output"));
    }
    if matches!(name,"workspace_write"|"workspace_replace"|"workspace_replace_range"|"file_write")
        &&result["written"]!=true{
        return Some(format!("{name} did not confirm a file mutation"));
    }
    if matches!(name,"shell_exec"|"terminal_exec")&&result["exitCode"]!=0{
        return Some(format!("{name} failed with exitCode {}",result["exitCode"]));
    }
    if result.get("statusCode").or_else(||result.get("status"))
        .and_then(Value::as_u64).is_some_and(|code|code>=400){
        return Some(format!("{name} returned HTTP error"));
    }
    None
}
// These aliases preserve the product tool contract; the execution implementation
// is the upstream Pi Durable coding tool, not the Rust local-tool dispatcher.
fn pi_local_tool(name:&str)->bool{
    matches!(name,"workspace_read"|"workspace_write"|"workspace_replace"|"file_read"|"file_write"|"shell_exec")
}
async fn authorized_tool(context:&JobContext,job:&Value,session:&str,workspace:&Path,
    catalog:&[ToolSpec],action:&Action,native:bool)->Result<Value,String>{
    let spec=catalog.iter().find(|t|t.name==action.tool)
        .ok_or("Pi requested a tool outside the owner's frozen allowlist")?;
    dominion_agent_sdk::runtime::schema::validate_arguments(&spec.schema,&action.arguments)?;
    if native!=pi_local_tool(&action.tool){return Err("Wrong Pi tool implementation boundary".into());}
    let native_path=if native&&action.tool!="shell_exec"{
        let raw=action.arguments["path"].as_str().ok_or("Missing Pi file path")?;
        if action.tool.starts_with("workspace_"){
            Some(tools::resolve_workspace(workspace,raw)?)
        }else{
            let path=PathBuf::from(raw);
            if !path.is_absolute(){return Err("Absolute file path required".into());}
            Some(path)
        }
    }else{None};
    // The optional versioned/preflight mutation contract is not part of Pi's
    // coding tools. Do not silently downgrade it into an unconditional write.
    if native&&matches!(action.tool.as_str(),"workspace_write"|"workspace_replace"|"file_write")
        &&(action.arguments["expectedSha256"].is_string()||
            context.state.store.get("execution",&context.job_id).is_some_and(|e|e["preflightPolicy"].is_object())){
        return Err("Conditional writes require the explicit versioned range-edit tool".into());
    }
    context.ensure_running()?;
    let current=context.state.store.get("job",&context.job_id)
        .ok_or("Running Pi job disappeared")?;
    if !external::job_authorized(&context.state,&current){
        return Err("Plugin authority revoked".into());
    }
    let operation_id=format!("pi-op-{}-{}",context.job_id,action.id);
    // Durable tool task IDs are stable after reopening. Replaying the host
    // request may retrieve a known result, but never repeat an unknown effect.
    if let Some(old)=context.state.store.get("execution_operation",&operation_id){
        if native{return Err("Interrupted native Pi tool cannot be automatically repeated".into());}
        if old["piTaskId"]!=action.id||old["tool"]!=action.tool||old["arguments"]!=action.arguments
            ||old["outcomeUnknown"]!=false{
            return Err("Pi effect identity or outcome is uncertain; no replay".into());
        }
        return match old["status"].as_str(){
            Some("completed")=>Ok(old["result"].clone()),
            Some("failed")=>Err(old["error"].as_str().unwrap_or("Previously failed tool").to_owned()),
            _=>Err("Pi external effect not settled".into()),
        };
    }
    let operation=json!({"id":operation_id,"runId":context.job_id,"sessionId":session,
        "piTaskId":action.id,
        "tool":action.tool,"arguments":action.arguments,"args":action.arguments,"status":"running",
        "outcomeUnknown":true,"phase":"requested",
        "startedAt":chrono::Utc::now().to_rfc3339()});
    context.state.store.put_if_absent("execution_operation",&operation)
        .ok_or("Pi operation intent already exists or could not be persisted")?;
    let expected_directive=current["nativeDirective"].clone();
    let result=async{
        if external::job_tool_requires_approval(&context.state,&current,&action.tool)
            &&!chat::approve_native_tool(&context.state,session,&action.tool,
                &action.arguments,&context.job_id,&operation_id).await{
            return Err("Pi tool operation not approved".into());
        }
        context.ensure_running()?;
        let latest=context.state.store.get("job",&context.job_id)
            .ok_or("Pi job disappeared after approval")?;
        if latest["nativeDirective"]!=expected_directive
            ||!external::job_authorized(&context.state,&latest){
            return Err("Owner changed task or revoked authorization".into());
        }
        if native{
            return Ok(json!({"nativePermit":true,"path":native_path,"cwd":if action.tool=="shell_exec"{
                action.arguments["cwd"].as_str().map(PathBuf::from).unwrap_or_else(||workspace.to_path_buf())
            }else{workspace.to_path_buf()}}));
        }
        let value=if external::is_external(&action.tool){
            let contract=external::verify_external_contract(&context.state,&latest,spec)?;
            external::call_pinned_external(&context.state,spec,&action.arguments,&contract).await?
        }else{
            let tool_context=tools::ToolContext{workspace,store:&context.state.store,
                state:&context.state,session_id:session,agent_id:job["input"]["agentId"].as_str(),
                tools_enabled:true,tools_execution_enabled:true};
            tools::execute(&tool_context,&action.tool,&action.arguments,&context.job_id).await?
        };
        if let Some(error)=tool_failure(&action.tool,&value){return Err(error)}
        Ok(value)
    }.await;
    if native&&result.is_ok(){return result;}
    let patch=match &result{
        Ok(value)=>json!({"status":"completed","outcomeUnknown":false,"result":value,
            "finishedAt":chrono::Utc::now().to_rfc3339()}),
        Err(error)=>json!({"status":"failed","outcomeUnknown":false,"error":error,
            "finishedAt":chrono::Utc::now().to_rfc3339()})
    };
    context.state.store.patch_if("execution_operation",&operation_id,"status",
        &json!("running"),&patch)
        .ok_or("Pi tool result checkpoint was lost; outcome requires review")?;
    result
}
pub async fn run(context:&JobContext,job:&Value)->Result<Value,String>{
    run_with_sink(context,job,None).await
}
pub async fn run_with_sink(context:&JobContext,job:&Value,
    sink:Option<&tokio::sync::mpsc::UnboundedSender<Value>>)->Result<Value,String>{
    let input=&job["input"];
    let task=input["prompt"].as_str().filter(|s|!s.trim().is_empty())
        .ok_or("Pi agent prompt cannot be empty")?;
    let recovering=job["nativePiRecovery"]==true && job["nativePi"]["resumeVersion"]==1;
    if job["nativePi"].is_object()&&!recovering{
        return Ok(json!({"status":"needs_review",
            "reason":"Previous Pi session may contain uncommitted model/tool work; inspect receipts before resuming",
            "sessionId":job["sessionId"],"snapshot":job["nativeState"]}));
    }
    if !external::job_authorized(&context.state,job){
        return Err("Plugin connection revoked before Pi execution".into());
    }
    let workspace=crate::features::collaboration::worktree::for_job(&context.state,job)?;
    let provider=if recovering{job["nativeRoute"]["providerId"].as_str().ok_or("needs_review: Pi recovery provider missing")?}
        else{input["providerId"].as_str().unwrap_or("")};
    let requested_model=if recovering{job["nativeRoute"]["model"].as_str()}else{input["model"].as_str()};
    let agent=input["agentId"].as_str().and_then(|id|context.state.store.get("agent",id));
    let provider=if provider.is_empty(){agent.as_ref()
        .and_then(|a|a["providerId"].as_str()).unwrap_or("")}else{provider};
    let model=requested_model.or_else(||agent.as_ref().and_then(|a|a["model"].as_str()));
    let (route,route_record)=crate::engine::native_routing::choose(&context.state,provider,model,
        &input["nativeRoutingPolicy"],task,input["ownerInstructions"].as_str().unwrap_or(""))?;
    if route.kind=="cli"||route.kind=="codex"{
        return Err("Configure a Pi-compatible model endpoint for this provider route".into());
    }
    let api=if route.kind=="anthropic"{"anthropic-messages"}else{"openai-completions"};
    let session=if let Some(id)=job["sessionId"].as_str().or_else(||input["sessionId"].as_str()){
        id.to_string()
    }else{
        context.state.store.put("session",&json!({"title":task.chars().take(100).collect::<String>(),
            "agentId":input["agentId"],"providerId":route.id,"model":route.model}))
            .and_then(|saved|saved["id"].as_str().map(str::to_string))
            .ok_or("Could not create DOMINION Pi session")?
    };
    let mut catalog=Vec::new();
    // Pi, not a Rust keyword/shape heuristic, decides whether an authorized
    // tool is needed. A harmless-looking question may still require retrieval
    // or execution; suppressing the catalog bypasses native Pi tool_search.
    // Plain chat is tool-free because its explicit owner mode disables tools.
    if input["toolsEnabled"]!=false&&input["toolsExecutionEnabled"]!=false{
        let requested:Option<HashSet<&str>>=input["allowedTools"].as_array()
            .map(|items|items.iter().filter_map(Value::as_str).collect());
        for tool in tools::definitions_for(&context.state){
            let f=&tool["function"];
            if let Some(name)=f["name"].as_str(){
                if requested.as_ref().is_some_and(|allowed|!allowed.contains(name)){continue}
                catalog.push(ToolSpec{name:name.to_owned(),
                    description:f["description"].as_str().unwrap_or("").to_owned(),
                    schema:f["parameters"].clone(),
                    read_only:dominion_agent_sdk::runtime::builtin_is_read_only(name)});
            }
        }
        for tool in external::native_external_tools(&context.state).await{
            if requested.as_ref().is_some_and(|allowed|!allowed.contains(tool.name.as_str())){continue}
            catalog.push(tool);
        }
    }
    // Keep the native Pi tool prefix stable across turns even if MCP discovery
    // order changes. Stable schemas increase opportunities for provider caching.
    // Reject ambiguous duplicate names before Pi receives a frozen catalog.
    catalog.sort_unstable_by(|a,b|a.name.cmp(&b.name));
    if catalog.windows(2).any(|pair|pair[0].name==pair[1].name){
        return Err("Duplicate owner-approved Pi tool name".into());
    }
    // Only frozen host tools are registered. Upstream Pi owns deferred discovery.
    // The approved subset is already frozen above. A large explicit subset
    // still needs upstream Pi discovery; otherwise its full schemas inflate
    // every prompt and turn owner's allowlist into a caching penalty.
    let deferred_tools=if catalog.len()>14{
        catalog.iter().filter(|t|!matches!(t.name.as_str(),
            "workspace_read"|"workspace_write"|"workspace_replace"|
            "workspace_list"|"shell_exec"|"web_search"|"file_read"))
            .map(|t|t.name.clone()).collect::<Vec<_>>()
    }else{Vec::new()};
    if catalog.iter().any(|t|t.name.contains('*')||t.name.starts_with('+')||
        t.name.starts_with('-')||matches!(t.name.as_str(),"tool_search"|"codemode")){
        return Err("Host tool name collides with Pi's reserved tool namespace".into());
    }
    let checks=if input["checks"].is_array(){
        serde_json::from_value::<Vec<Criterion>>(input["checks"].clone())
            .map_err(|e|format!("Invalid Pi acceptance checks: {e}"))?
    }else{Vec::new()};
    let mut limits=if input["limits"].is_object(){
        serde_json::from_value::<dominion_sdk::harness::Limits>(input["limits"].clone())
            .map_err(|e|format!("Invalid Pi limits: {e}"))?
    }else{dominion_sdk::harness::Limits::default()};
    // The Rust SDK and legacy harnessCompat HTTP facade declare their
    // budgets directly on input; migrate them into Pi's actual admission.
    if let Some(n)=input["maxSteps"].as_u64(){limits.max_steps=n as usize;}
    if let Some(n)=input["maxModelCalls"].as_u64(){limits.max_model_calls=n as usize;}
    if let Some(n)=input["maxToolCalls"].as_u64(){limits.max_tool_calls=n as usize;}
    let request=RunRequest{id:context.job_id.clone(),instruction:task.to_owned(),
        owner_instructions:input["ownerInstructions"].as_str().unwrap_or("").to_owned(),
        strategy:Default::default(),limits,
        allowed_tools:catalog.iter().map(|t|t.name.clone()).collect(),
        checks,require_evidence:input["requireEvidence"].as_bool()
            .unwrap_or_else(||super::verification::looks_actionable(task))
            ||input["acceptanceChecks"].as_array().is_some_and(|v|!v.is_empty())};
    request.validate()?;
    let binding=crate::engine::native_routing::binding(&route);
    if recovering&&job["nativePi"]["routeBinding"]!=binding{
        return Err("needs_review: Pi recovery route changed".into());
    }
    let fingerprint=super::native_evidence::digest(&json!({"tools":catalog,
        "checks":request.checks,"requireEvidence":request.require_evidence}));
    let dir=if input["piChat"]==true {
        let key=input["piSessionKey"].as_str().ok_or("Pi chat session key missing")?;
        let name=crate::engine::memory::stable_id(&[key]);
        context.state.config.data_dir.join("pi-agent/chats").join(name)
    }else{context.state.config.data_dir.join("pi-agent").join(&context.job_id)};
    let agent_dir=dir.join("config");
    let session_dir=dir.join("sessions");
    std::fs::create_dir_all(&agent_dir).map_err(|e|e.to_string())?;
    std::fs::create_dir_all(&session_dir).map_err(|e|e.to_string())?;
    let thinking_effort=input["piReasoningEffort"].as_str().or_else(||input["reasoningEffort"].as_str())
        .filter(|effort|!effort.is_empty());
    let thinking_requested=input["piThinkingRequested"].as_bool().or_else(||input["thinking"].as_bool());
    let disable_thinking=match thinking_effort{
        Some("none"|"off")=>true,Some(_)=>false,None=>thinking_requested==Some(false)
    };
    let model_config=agent_dir.join("models.json");
    std::fs::write(&model_config,serde_json::to_vec(&json!({"providers":{
        "dominion-route":{"api":api,"baseUrl":route.base_url,
            "apiKey":"$DOMINION_PI_API_KEY","models":[{
                "id":route.model,"reasoning":route.capabilities.reasoning==Some(true),
                "input":if route.capabilities.vision==Some(false){json!(["text"])}
                    else{json!(["text","image"])},
                "samplingParams":if route.reasoning_protocol=="deepseek"&&disable_thinking{
                    json!({"thinking":{"type":"disabled"}})
                }else{json!({})},
                "contextWindow":route.context_tokens.unwrap_or(131072),
                "maxTokens":route.max_output_tokens.unwrap_or(8192)
            }]}}})).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    let bridge=bridge_path();
    if !bridge.is_file(){return Err(format!("Pi bridge missing: {}",bridge.display()))}
    let agent_prompt=agent.as_ref().and_then(|a|a["systemPrompt"].as_str()).unwrap_or("");
    let scope=crate::engine::memory::MemoryScope::for_session(&context.state.store,&session,
        input["agentId"].as_str());
    let (memory,memory_refs)=if input["piChat"]==true{
        (input["piDynamicContext"].as_str().unwrap_or("").to_owned(),
            input["piMemoryRefs"].as_array().cloned().unwrap_or_default())
    }else if input["pluginPrivateConversation"]==true{
        (String::new(),Vec::<Value>::new())
    }else{
        let (block,rows)=crate::engine::memory::context_block_with_manifest(
            &context.state.store,&scope,task);
        (block.unwrap_or_default(),rows)
    };
    // Keep system prompt stable for provider prefix caching. Dynamic memory
    // evidence is appended to the current turn, not the cached prefix.
    let skill_evidence=if input["pluginPrivateConversation"]==true {
        String::new()
    }else{
        crate::integrations::skills::discovery::initial_context(
            &context.state.store,&scope,task,
            catalog.iter().any(|tool|tool.name=="skill_search"))
    };
    // Skills are recomputed from live owner approvals every turn, not written
    // into a persistent Pi user message. Revocation must remove skill instructions
    // from the *next* request, even when the Pi conversation is reused.
    let system_prompt=if let Some(prepared)=input["piSystemPrompt"].as_str(){
        format!("{prepared}\n{skill_evidence}")
    }else{
        format!("You are DOMINION, an autonomous assistant. Verify external effects.\n{}\nOwner instructions:\n{}\n{}",
            agent_prompt.chars().take(4000).collect::<String>(),request.owner_instructions,
            skill_evidence)
    };
    let mut images=Vec::<Value>::new();
    let mut attachment_context=String::new();
    let ids=crate::engine::attachments::ids(&input["attachmentIds"])?;
    if !ids.is_empty(){
        use base64::{Engine as _,engine::general_purpose::STANDARD};
        for record in crate::engine::attachments::validate_ids(&context.state,&session,&ids)?{
            let id=record["id"].as_str().ok_or("Pi attachment ID missing")?;
            let (_,bytes)=crate::engine::attachments::read(&context.state,id)?;
            let name=record["name"].as_str().unwrap_or("attachment");
            let kind=record["sourceKind"].as_str().unwrap_or("");
            if kind=="image"{
                if route.capabilities.vision==Some(false){
                    return Err("Selected model explicitly disallows vision input".into());
                }
                images.push(json!({"type":"image",
                    "data":STANDARD.encode(&bytes),
                    "mimeType":record["mimeType"]}));
            }else if kind=="pdf"{
                let extraction=context.state.store.get("attachment_extraction",
                    &format!("attachment-extract-{id}"));
                let text=extraction.as_ref().and_then(|value|value["text"].as_str())
                    .ok_or("PDF attachment has no extractable text for Pi")?;
                attachment_context.push_str(&format!("\nAttachment {name} (PDF text):\n"));
                attachment_context.extend(text.chars().take(18000));
            }else if kind=="text"{
                let text=String::from_utf8(bytes).map_err(|e|e.to_string())?;
                attachment_context.push_str(&format!("\nAttachment {name} (text):\n"));
                attachment_context.extend(text.chars().take(18000));
            }else{
                return Err(format!("Pi cannot read unsupported binary attachment {name}"));
            }
        }
    }
    // The user turn is immutable. Scoped memory is a request-only
    // Pi beforeRequest hook, never duplicated into the durable transcript.
    let pi_prompt=if attachment_context.is_empty(){task.to_owned()}else{
        format!("{task}\n\n[Owner attachments]\n{attachment_context}")
    };
    let dynamic_context=memory.chars().take(if input["piChat"]==true{32000}else{5000}).collect::<String>();
    // Pin the complete owner-approved request. Recovery reopens the same
    // submission only; it cannot rebind an old task to changed permissions,
    // workspace, model, input or instructions.
    let start_fingerprint=super::native_evidence::digest(&json!({
        "workspace":workspace,"route":binding,"tools":fingerprint,
        "system":system_prompt,"prompt":pi_prompt,"dynamicContext":dynamic_context,
        "images":images,"limits":request.limits,
        "thinking":thinking_requested,"effort":thinking_effort
    }));
    if recovering&&job["nativePi"]["startFingerprint"]!=start_fingerprint{
        return Err("needs_review: Pi recovery input or authority changed".into());
    }
    let prior_execution=if recovering{
        let previous=context.state.store.get("execution",&context.job_id)
            .ok_or("needs_review: Pi recovery admission record missing")?;
        if previous["status"]!="running"||previous["piModelInFlight"]!=false
            ||context.state.store.run_has_uncertain_operation(&context.job_id)?{
            return Err("needs_review: Pi recovery has an uncertain external effect".into());
        }
        previous
    }else{Value::Null};
    let prior_calls=prior_execution["piAdmittedModelCalls"].as_u64().unwrap_or(0) as usize;
    let prior_usage=prior_execution["piSettledUsage"].clone();
    let child=Command::new(std::env::var("DOMINION_PI_NODE").unwrap_or_else(|_|"node".into()))
        .arg(&bridge).current_dir(&workspace)
        .env("DOMINION_PI_API_KEY",if route.api_key.is_empty(){"local"}else{&route.api_key})
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .kill_on_drop(true).spawn().map_err(|e|format!("Cannot launch Pi SDK: {e}"))?;
    let mut child=child;
    let stderr=child.stderr.take().ok_or("Pi bridge stderr unavailable")?;
    let mut diagnostics=tokio::spawn(async move {
        use tokio::io::AsyncReadExt;
        let mut bytes=Vec::new();
        let mut stderr=stderr;
        let mut chunk=[0u8;8192];
        while let Ok(n)=stderr.read(&mut chunk).await{
            if n==0{break}
            let remaining=32768usize.saturating_sub(bytes.len());
            bytes.extend_from_slice(&chunk[..n.min(remaining)]);
        }
        bytes
    });
    let mut stdin=child.stdin.take().ok_or("Pi bridge stdin missing")?;
    let stdout=child.stdout.take().ok_or("Pi bridge stdout missing")?;
    let mut reader=BufReader::new(stdout).lines();
    let mut snapshot=Snapshot::from_request(&request);
    snapshot.algorithm_id=Some(PI_PROTOCOL.to_string());
    // The SDK panel expects the real host execution record under the SAME
    // stable run ID, not an invented runRef. Chat already owns its execution.
    if input["piChat"]!=true&&!recovering {
        context.state.store.put_if_absent("execution",&json!({
            "id":context.job_id,"status":"running","sessionId":session,
            "task":task,"startedAt":chrono::Utc::now().to_rfc3339()
        })).ok_or("Could not create Pi SDK execution journal")?;
    }
    if !recovering{
        context.state.store.patch_if("execution",&context.job_id,"status",&json!("running"),
            &json!({"piAdmissionVersion":1,"piModelInFlight":false,
                "piAdmittedModelCalls":0,"piSettledModelTokens":0,
                "piSettledUsage":{"input":0,"output":0,"cacheRead":0,"cacheWrite":0,"total":0}}))
            .ok_or("Could not initialize Pi model admission journal")?;
    }
    // The host's effect receipts are external idempotency evidence, not an
    // alternative agent checkpoint. Build a presentation snapshot from them.
    if recovering{
        for op in context.state.store.execution_operations(&context.job_id)?{
            if op["outcomeUnknown"]!=false||!matches!(op["status"].as_str(),Some("completed"|"failed")){
                return Err("needs_review: unresolved Pi effect".into());
            }
            let id=op["piTaskId"].as_str().ok_or("needs_review: legacy effect cannot be replayed")?;
            snapshot.receipts.push(Receipt{id:id.to_owned(),
                tool:op["tool"].as_str().unwrap_or("").to_owned(),
                arguments:op["arguments"].clone(),success:op["status"]=="completed",
                result:if op["status"]=="completed"{op["result"].clone()}else{json!({"error":op["error"]})},
                step:snapshot.step+1});
            snapshot.step+=1;
        }
    }
    let source=json!({"id":format!("native-user-{}",context.job_id),
        "session_id":session,"role":"user","content":task,
        "metadata":{"authorKind":"owner","source":"pi-sdk","jobId":context.job_id}});
    if input["piChat"]!=true&&context.state.store.message(source["id"].as_str().unwrap_or("")).is_none(){
        context.state.store.write_message(&source).ok_or("Cannot save Pi owner message")?;
    }
    context.checkpoint(json!({"sessionId":session,"nativeRoute":route_record,
        "nativeToolAuthoritySha256":fingerprint,
        "nativeAlgorithm":{"id":PI_PROTOCOL,"revision":"1.7.0"},
        "nativePi":{"runtime":"pi-durable-1.7.0","routeBinding":binding,
            "resumeVersion":1,"startFingerprint":start_fingerprint},
        "nativeInFlight":true}))?;
    let start=json!({"type":"start","cwd":workspace,"agentDir":agent_dir,
        "sessionDir":session_dir,"modelsPath":model_config,"model":route.model,
        "requestId":context.job_id,"resume":recovering,
        "priorBudget":{"calls":prior_calls,"tokens":prior_usage,
            "toolIds":snapshot.receipts.iter().map(|r|r.id.clone()).collect::<Vec<_>>()},
        "systemPrompt":system_prompt,"prompt":pi_prompt,"tools":catalog,
        "dynamicContext":dynamic_context,"compactOnly":input["piCompact"]==true,
        "roomContext":input["roomId"].is_string(),
        "deferredTools":deferred_tools,"nativeLocalTools":true,
        "images":images,
        "continueRecent":input["piChat"]==true,
        "plainMode":input["piPlain"]==true,
        "thinkingRequested":thinking_requested,"thinkingEffort":thinking_effort,
        "importHistory":input["piChat"]==true&&!input["roomId"].is_string(),
        "limits":{"maxModelCalls":request.limits.max_model_calls,
            "maxSteps":request.limits.max_steps,
            "maxToolCalls":request.limits.max_tool_calls,
            "maxEstimatedTokens":request.limits.max_estimated_tokens,
            "maxElapsedMs":900000}});
    stdin.write_all(start.to_string().as_bytes()).await.map_err(|e|e.to_string())?;
    stdin.write_all(b"\n").await.map_err(|e|e.to_string())?;
    stdin.flush().await.map_err(|e|e.to_string())?;
    let mut pending_local=std::collections::HashMap::<String,Action>::new();
    let mut history_imported=false;
    let mut settled=false;
    let mut bridge_ready=false;
    let mut model_stats=Value::Null;
    let mut reasoning=String::new();
    let mut first_token_ms=Value::Null;
    let mut model_elapsed_ms=Value::Null;
    let mut pi_error=None::<String>;
    let model_deadline=std::time::Instant::now();
    let mut model_permit:Option<(String,tokio::sync::OwnedSemaphorePermit)>=None;
    let mut admitted_model_calls=prior_calls;
    let mut settled_model_tokens=prior_execution["piSettledModelTokens"].as_u64().unwrap_or(0);
    let mut settled_usage=if prior_usage.is_object(){prior_usage}else{
        json!({"input":0,"output":0,"cacheRead":0,"cacheWrite":0,"total":0})};
    let mut model_outcome_unknown=false;
    let mut model_failure_detail=None::<String>;
    let model_call_limit=request.limits.max_steps.min(request.limits.max_model_calls)
        .min(if input["piPlain"]==true{1}else{usize::MAX});
    loop{
        // Protect even a completely silent provider stream. Pi's event-side
        // budget cannot fire when the remote model emits no more events.
        if model_deadline.elapsed()>std::time::Duration::from_secs(900){
            pi_error=Some("Pi provider exceeded the maximum wall-clock duration; paid outcome requires review".into());
            break;
        }
        let line=tokio::time::timeout(std::time::Duration::from_secs(1),reader.next_line()).await;
        let text=match line{
            Ok(Ok(Some(line)))=>{context.ensure_running()?;line},
            Ok(Ok(None))=>break,
            Ok(Err(error))=>return Err(format!("Pi bridge read error: {error}")),
            Err(_)=>{context.ensure_running()?;continue;}
        };
        if text.len()>MAX_BRIDGE_LINE{return Err("Pi bridge record too large".into())}
        let event:Value=serde_json::from_str(&text).map_err(|_|"Invalid Pi JSONL frame")?;
        match event["type"].as_str(){
            Some("ready")=>{
                if bridge_ready||event["protocolVersion"]!=1
                    ||event["runtime"]!="pi-durable-1.7.0"
                    ||event["conversationId"].as_str().is_none_or(str::is_empty){
                    return Err("Pi bridge protocol/runtime mismatch or duplicate ready".into());
                }
                bridge_ready=true;
                context.emit(json!({"type":"pi_ready","thinkingLevel":event["thinkingLevel"],
                    "runtime":event["runtime"],"conversationId":event["conversationId"]}));
            },
            Some("history_import")=>{
                // Pi requests legacy history only for an empty native transcript.
                context.ensure_running()?;
                if history_imported||input["piChat"]!=true||input["roomId"].is_string()
                    ||event["id"]!="legacy-history"||admitted_model_calls!=prior_calls{
                    return Err("Unexpected Pi legacy history import".into());
                }
                history_imported=true;
                let initial_history=if input["piChat"]==true&&!input["roomId"].is_string() {
        let exclude=input["replyToMessageId"].as_str();
        let actor=input["agentId"].as_str();
        context.state.store.messages(&session).into_iter()
            // Pi session history is *per actor*. A peer in a Room is
            // untrusted reference context, not this actor's assistant role.
            // Plain chat must not import an agent persona's previous answer.
            .filter(|message|{
                if message["id"].as_str()==exclude{return false;}
                match message["role"].as_str(){
                    Some("user")=>message["metadata"]["authorKind"]=="owner",
                    Some("assistant")=>message["agent_id"].as_str()==actor,
                    _=>false,
                }
            })
            .rev().take(50).collect::<Vec<_>>().into_iter().rev()
            .map(|message|json!({"role":message["role"],
                "content":message["content"].as_str().unwrap_or("").chars().take(12000)
                    .collect::<String>(),
                "createdAt":message["created_at"]})).collect::<Vec<_>>()
    }else{Vec::new()};
                let reply=json!({"type":"history_result","id":"legacy-history",
                    "ok":true,"messages":initial_history});
                stdin.write_all(reply.to_string().as_bytes()).await.map_err(|e|e.to_string())?;
                stdin.write_all(b"\n").await.map_err(|e|e.to_string())?;
                stdin.flush().await.map_err(|e|e.to_string())?;
            }
            Some("model_admission")=>{
                if !bridge_ready{return Err("Pi model request before compatible bridge ready".into());}
                let id=event["id"].as_str().filter(|id|id.len()<=128&&!id.is_empty())
                    .ok_or("Pi model admission ID invalid")?;
                let admission=async{
                    context.ensure_running()?;
                    if model_outcome_unknown||model_permit.is_some()||admitted_model_calls>=model_call_limit
                        ||settled_model_tokens>=request.limits.max_estimated_tokens{
                        return Err("Pi model admission budget exhausted or another request is in flight".to_owned());
                    }
                    let current=context.state.store.get("job",&context.job_id)
                        .ok_or("Running Pi job disappeared")?;
                    if !external::job_authorized(&context.state,&current){
                        return Err("Plugin authority revoked before model request".into());
                    }
                    let permit=tokio::time::timeout(std::time::Duration::from_secs(30),
                        crate::engine::gateway::acquire(&route.base_url,route.local)).await
                        .map_err(|_|"Timed out waiting for provider generation slot".to_owned())?;
                    context.ensure_running()?;
                    crate::engine::gateway::reserve_generation(&route.base_url,&route.model,
                        route.requests_per_minute)?;
                    context.state.store.patch_if_all("execution",&context.job_id,
                        &[("status",&json!("running")),("piModelInFlight",&json!(false))],
                        &json!({"piModelInFlight":true,"piModelAdmissionId":id,
                            "piAdmittedModelCalls":admitted_model_calls+1}))
                        .ok_or("Pi model admission rejected by durable execution fence")?;
                    Ok::<_,String>(permit)
                }.await;
                let reply=match admission{
                    Ok(permit)=>{
                        model_permit=Some((id.to_owned(),permit));
                        admitted_model_calls+=1;
                        json!({"type":"model_admission_result","id":id,"ok":true})
                    },
                    Err(error)=>json!({"type":"model_admission_result","id":id,"ok":false,"error":error}),
                };
                stdin.write_all(reply.to_string().as_bytes()).await.map_err(|e|e.to_string())?;
                stdin.write_all(b"\n").await.map_err(|e|e.to_string())?;
                stdin.flush().await.map_err(|e|e.to_string())?;
            }
            Some("model_settled")=>{
                let id=event["id"].as_str().ok_or("Pi model settlement ID missing")?;
                if model_permit.as_ref().map(|(key,_)|key.as_str())!=Some(id){
                    return Err("Pi model settlement does not match active admission".into());
                }
                for (key,source) in [("input","input"),("output","output"),
                    ("cacheRead","cacheRead"),("cacheWrite","cacheWrite"),("total","totalTokens")]{
                    settled_usage[key]=json!(settled_usage[key].as_u64().unwrap_or(0)
                        .saturating_add(event["usage"][source].as_u64().unwrap_or(0)));
                }
                settled_model_tokens=settled_usage["total"].as_u64().unwrap_or(0);
                if let Some(error)=event["errorMessage"].as_str().filter(|s|!s.is_empty()){
                    model_failure_detail=Some(error.chars().take(600).collect());
                }
                model_outcome_unknown|=event["outcomeUnknown"]==true
                    ||matches!(event["stopReason"].as_str(),Some("error"|"aborted"));
                if !model_outcome_unknown{
                    context.state.store.patch_if_all("execution",&context.job_id,
                        &[("status",&json!("running")),("piModelAdmissionId",&json!(id)),
                            ("piModelInFlight",&json!(true))],
                        &json!({"piModelInFlight":false,"piSettledModelTokens":settled_model_tokens,
                            "piSettledUsage":settled_usage}))
                        .ok_or("Pi model settlement rejected by durable execution fence")?;
                }
                model_permit.take();
                if event["rateLimited"]==true{
                    crate::engine::gateway::mark_rate_limited(&route.base_url,&route.model);
                }
            }
            Some("delta")=>{
                context.state.bus.emit(json!({"type":"job_event","jobId":context.job_id,
                    "event":{"type":"text_delta","delta":event["text"]}}));
                if let Some(tx)=sink{let _=tx.send(json!({"type":"text","text":event["text"]}));}
            },
            Some("reasoning_delta")=>{
                if let Some(chunk)=event["text"].as_str(){
                    if reasoning.len()<128*1024{reasoning.push_str(chunk);}
                    if let Some(tx)=sink{let _=tx.send(json!({"type":"reasoning","text":chunk}));}
                }
            },
            Some("native_tool_begin")=>{
                let id=event["id"].as_str().ok_or("Pi tool id missing")?;
                let name=event["name"].as_str().ok_or("Pi tool name missing")?;
                if pending_local.contains_key(id)||snapshot.receipts.len()+pending_local.len()>=request.limits.max_tool_calls{
                    return Err("Pi local tool admission limit exceeded".into());
                }
                let action=Action{id:id.to_owned(),tool:name.to_owned(),
                    arguments:event["arguments"].clone(),depends_on:vec![]};
                if let Some(tx)=sink{let _=tx.send(json!({"type":"tool_start","name":name,"id":id,"arguments":action.arguments}));}
                let outcome=authorized_tool(context,job,&session,&workspace,&catalog,&action,true).await;
                let reply=match outcome{
                    Ok(value)=>{pending_local.insert(id.to_owned(),action);
                        json!({"type":"native_tool_permit","id":id,"ok":true,"result":value})},
                    Err(error)=>{
                        if let Some(tx)=sink{let _=tx.send(json!({"type":"tool_error","name":name,"id":id,"error":error}));}
                        json!({"type":"native_tool_permit","id":id,"ok":false,"error":error})
                    }
                };
                stdin.write_all(reply.to_string().as_bytes()).await.map_err(|e|e.to_string())?;
                stdin.write_all(b"\n").await.map_err(|e|e.to_string())?;
                stdin.flush().await.map_err(|e|e.to_string())?;
            }
            Some("native_tool_end")=>{
                let id=event["id"].as_str().ok_or("Pi local result missing identity")?;
                let action=pending_local.remove(id).ok_or("Pi local result has no admission")?;
                let value=event["result"].clone();
                let error=if event["ok"]==true{tool_failure(&action.tool,&value)}
                    else{Some(event["error"].as_str().unwrap_or("Pi tool failed").chars().take(1200).collect())};
                let success=error.is_none();
                // A thrown mutation or interrupted shell has an uncertain effect.
                let uncertain=event["outcomeUnknown"]==true;
                let operation_id=format!("pi-op-{}-{}",context.job_id,id);
                context.state.store.patch_if("execution_operation",&operation_id,"status",&json!("running"),
                    &json!({"status":if uncertain{"needs_review"}else if success{"completed"}else{"failed"},
                        "outcomeUnknown":uncertain,"result":value,"error":error,
                        "implementation":"pi-durable-1.7.0/coding-tools","finishedAt":chrono::Utc::now().to_rfc3339()}))
                    .ok_or("Pi local result could not be settled")?;
                snapshot.receipts.push(Receipt{id:id.to_owned(),tool:action.tool.clone(),
                    arguments:action.arguments.clone(),success:success&&!uncertain,result:value.clone(),step:snapshot.step+1});
                snapshot.step+=1;
                if let Some(tx)=sink{let _=tx.send(if success{
                    json!({"type":"tool_end","name":action.tool,"id":id,"arguments":action.arguments,"result":value})
                }else{json!({"type":"tool_error","name":action.tool,"id":id,"error":error})});}
                let reply=json!({"type":"native_tool_settled","id":id,"ok":true});
                stdin.write_all(reply.to_string().as_bytes()).await.map_err(|e|e.to_string())?;
                stdin.write_all(b"\n").await.map_err(|e|e.to_string())?;
                stdin.flush().await.map_err(|e|e.to_string())?;
            }
            Some("tool_call")=>{
                let id=event["id"].as_str().ok_or("Pi tool id missing")?;
                let name=event["name"].as_str().ok_or("Pi tool name missing")?;
                let already_recorded=snapshot.receipts.iter().any(|r|r.id==id);
                if !already_recorded&&snapshot.receipts.len()>=request.limits.max_tool_calls{
                    return Err("Pi tool-call budget exceeded".into());
                }
                let action=Action{id:id.to_string(),tool:name.to_string(),
                    arguments:event["arguments"].clone(),depends_on:vec![]};
                // Pi has already committed the tool task before asking the host.
                // Do not maintain another in-flight plan/checkpoint in Rust.
                if let Some(tx)=sink{let _=tx.send(json!({"type":"tool_start","name":action.tool,"id":id,"arguments":action.arguments}));}
                let outcome=authorized_tool(context,job,&session,&workspace,&catalog,&action,false).await;
                if let Some(tx)=sink{let _=tx.send(match &outcome{
                    Ok(value)=>json!({"type":"tool_end","name":action.tool,"id":id,"arguments":action.arguments,"result":value}),
                    Err(error)=>json!({"type":"tool_error","name":action.tool,"id":id,"arguments":action.arguments,"error":error}),
                });}
                let reply=match &outcome{
                    Ok(value)=>json!({"type":"tool_result","id":id,"ok":true,"result":value}),
                    Err(error)=>json!({"type":"tool_result","id":id,"ok":false,"error":error}),
                };
                if !already_recorded{
                    snapshot.receipts.push(Receipt{id:id.to_owned(),tool:action.tool.clone(),
                        arguments:action.arguments.clone(),success:outcome.is_ok(),
                        result:match &outcome{Ok(value)=>value.clone(),Err(error)=>json!({"error":error})},
                        step:snapshot.step+1});
                    snapshot.step+=1;
                }
                stdin.write_all(reply.to_string().as_bytes()).await.map_err(|e|e.to_string())?;
                stdin.write_all(b"\n").await.map_err(|e|e.to_string())?;
                stdin.flush().await.map_err(|e|e.to_string())?;
            }
            Some("event")=>{
                if matches!(event["tool"].as_str(),Some("tool_search"|"codemode")){
                    context.emit(json!({"type":"pi_tool_progress","name":event["tool"],
                        "event":event["name"]}));
                    if let Some(tx)=sink{let _=tx.send(json!({"type":"pi_tool_progress",
                        "name":event["tool"],"event":event["name"]}));}
                }
            }
            Some("done")=>{
                if !bridge_ready{return Err("Pi result before compatible bridge ready".into());}
                settled=true;
                snapshot.answer=event["answer"].as_str()
                    .filter(|text|!text.trim().is_empty()).map(str::to_string);
                snapshot.model_calls=event["modelCalls"].as_u64().unwrap_or(0) as usize;
                model_stats=event["stats"].clone();
                model_stats["turnTokens"]=event["tokensDelta"].clone();
                model_stats["piToolCalls"]=event["toolCalls"].clone();
                first_token_ms=event["firstTokenMs"].clone();
                model_elapsed_ms=event["modelElapsedMs"].clone();
                if let Some(full)=event["reasoning"].as_str(){
                    reasoning=full.chars().take(32768).collect();
                }
                if event["providerError"]==true||event["limitsExceeded"]==true{
                    pi_error=Some(event["errorMessage"].as_str().unwrap_or(
                        "Pi provider failed or agent exceeded the configured budget").chars().take(1200).collect());
                }
                break;
            }
            Some("error")=>{pi_error=Some(event["error"].as_str().unwrap_or("Pi failed").to_string());break;}
            _=>{}
        }
    }
    if model_permit.is_some(){
        model_outcome_unknown=true;
    }
    // Retain admission until the child has stopped; otherwise another local
    // model request could start while the old Pi process is still streaming.
    drop(stdin);
    // A Pi bridge can keep its stderr pipe open after the JSONL stream settles.
    // Waiting for that pipe without killing a stuck child deadlocks job settlement.
    if !matches!(tokio::time::timeout(std::time::Duration::from_secs(3),child.wait()).await,
        Ok(Ok(_))) {
        let _=child.start_kill();
        let _=tokio::time::timeout(std::time::Duration::from_secs(3),child.wait()).await;
    }
    let bytes=match tokio::time::timeout(std::time::Duration::from_secs(3),&mut diagnostics).await {
        Ok(Ok(bytes))=>bytes,
        _=>{diagnostics.abort(); Vec::new()},
    };
    drop(model_permit);
    if model_outcome_unknown||snapshot.model_calls!=admitted_model_calls{
        pi_error=Some(format!("Pi model admission or settlement is uncertain; inspect before retrying{}",
            model_failure_detail.as_ref().map(|detail|format!(": {detail}")).unwrap_or_default()));
    }
    snapshot.model_calls=snapshot.model_calls.max(admitted_model_calls);
    model_stats["admittedModelCalls"]=json!(admitted_model_calls);
    model_stats["settledModelTokens"]=json!(settled_model_tokens);
    model_stats["modelOutcomeUnknown"]=json!(model_outcome_unknown);
    let mut error_text=String::from_utf8_lossy(&bytes).chars().take(1200).collect::<String>();
    if !route.api_key.is_empty(){error_text=error_text.replace(&route.api_key,"[REDACTED]");}
    if !settled{snapshot.stop(Status::NeedsReview,
        pi_error.unwrap_or_else(||format!("Pi process exited without a settled result: {error_text}")));}
    else if let Some(error)=pi_error{snapshot.stop(Status::NeedsReview,error);}
    else if !pending_local.is_empty()||context.state.store.run_has_uncertain_operation(&context.job_id)?{
        snapshot.stop(Status::NeedsReview,"Pi tool outcome requires reconciliation");
    }
    else if input["piCompact"]==true{snapshot.status=Status::Completed;}
    else if snapshot.answer.is_none(){snapshot.stop(Status::NeedsReview,"Pi produced no final answer");}
    else{
        let mut all_pass=true;
        for criterion in &request.checks{
            let result=verify(criterion,&workspace,&snapshot.receipts);
            let passed=result.as_ref().is_ok_and(|v|*v);
            if !passed{all_pass=false;}
            snapshot.checks.push(dominion_sdk::harness::CheckResult{
                criterion:criterion.clone(),satisfied:passed,
                explanation:match result{Ok(true)=>"Verified by DOMINION host".into(),
                    Ok(false)=>"Acceptance check unsatisfied".into(),Err(error)=>error}});
        }
        let external_checks=&input["acceptanceChecks"];
        if external_checks.is_array(){
            let receipt_evidence=snapshot.receipts.iter().map(|r|{
                json!({"tool":r.tool,"arguments":r.arguments,"result":r.result,
                    "status":if r.success{"completed"}else{"failed"}})
            }).collect::<Vec<_>>();
            // Verify file evidence inside the *actual pinned job worktree*.
            // Checking the parent workspace could falsely accept a stale file
            // while an isolated team worker never changed its own artifact.
            let mut verification_state=context.state.clone();
            verification_state.config.workspace=workspace.clone();
            let gaps=super::verification::check_acceptance(
                &verification_state,task,external_checks,&receipt_evidence);
            if !gaps.is_empty(){all_pass=false;}
        }
        if !all_pass||(request.require_evidence&&request.checks.is_empty()
            &&!snapshot.receipts.iter().any(|r|r.success)){
            snapshot.stop(Status::NeedsReview,"Pi answer lacks required host verification evidence");
        }else{snapshot.status=Status::Completed;}
    }
    snapshot.charged_tokens=model_stats["turnTokens"]["total"].as_u64().unwrap_or(settled_model_tokens);
    let witness=super::native_evidence::artifact_witness(&workspace,&request.checks);
    context.checkpoint(json!({"nativeState":snapshot,"nativeInFlight":false,
        "nativeEvidenceFinal":witness,"nativePiStats":model_stats}))?;
    let status=serde_json::to_value(snapshot.status).unwrap_or(json!("needs_review"));
    if input["piChat"]!=true||input["piCompact"]==true {
        let saved=context.state.store.patch_if("execution",&context.job_id,
            "status",&json!("running"),&json!({
                "status":status,"finishedAt":chrono::Utc::now().to_rfc3339(),
                "toolCalls":snapshot.receipts.len(),"modelCalls":snapshot.model_calls,
                "estimatedTokens":snapshot.charged_tokens,"answer":snapshot.answer,
            })).ok_or("Pi execution journal could not be settled")?;
        context.state.bus.record("execution",&saved);
    }
    if input["piCompact"]!=true{
    if let Some(answer)=snapshot.answer.as_deref(){
        let message=json!({"id":format!("native-answer-{}",context.job_id),
            "session_id":session,"role":"assistant","content":answer,
            "agent_id":input["agentId"],"reasoning":reasoning,
            "metadata":{"authorKind":"agent","source":"pi-sdk",
                "runtime":if input["piPlain"]==true{"plain-chat"}else{"pi-sdk"},
                "memoryRefs":memory_refs,
                "usage":{"totalTokens":model_stats["turnTokens"]["total"],
                    "inputTokens":model_stats["turnTokens"]["input"],
                    "outputTokens":model_stats["turnTokens"]["output"],
                    "cacheReadTokens":model_stats["turnTokens"]["cacheRead"],
                    "cacheWriteTokens":model_stats["turnTokens"]["cacheWrite"]},
                "jobId":context.job_id,
                "executionId":context.job_id,"taskId":input["taskId"],
                "replyToMessageId":input["replyToMessageId"],"roomId":input["roomId"]}});
        context.save_native_answer(&message)?;
    }}
    Ok(json!({"status":status,"sessionId":session,"answer":snapshot.answer,
        "reason":snapshot.error,"modelCalls":snapshot.model_calls,
        "toolCalls":snapshot.receipts.len(),"checks":snapshot.checks,
        "receipts":snapshot.receipts,"piStats":model_stats,
        "firstTokenMs":first_token_ms,"modelElapsedMs":model_elapsed_ms}))
}


#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pi_tool_receipt_failures_do_not_become_successful() {
        assert!(tool_failure("workspace_write",&json!({"written":false})).is_some());
        assert!(tool_failure("shell_exec",&json!({"exitCode":1})).is_some());
        assert!(tool_failure("web_search",&json!({"statusCode":500})).is_some());
        assert!(tool_failure("workspace_write",&json!({"written":true})).is_none());
        assert!(tool_failure("shell_exec",&json!({"exitCode":0})).is_none());
    }
    #[test]
    fn pi_explicit_file_check_requires_actual_file() {
        let root=std::env::temp_dir().join(format!("pi-check-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let item=Criterion{kind:CriterionKind::FileExists,path:Some("proof.txt".into()),
            contains:None,tool:None};
        assert!(!verify(&item,&root,&[]).unwrap());
        std::fs::write(root.join("proof.txt"),"proof").unwrap();
        assert!(verify(&item,&root,&[]).unwrap());
        std::fs::remove_dir_all(root).unwrap();
    }
}
