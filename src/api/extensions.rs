use crate::engine;
use crate::state::AppState;
use axum::{extract::{Path,Query,State},http::StatusCode,response::{IntoResponse,Response},Json};
use serde_json::{json,Value};
use std::collections::HashMap;
use std::time::Duration;
use super::response::error;
pub(crate) mod plugin_catalog;
pub use plugin_catalog::search as plugin_search;

pub async fn list_tools(State(state): State<AppState>) -> Json<Value> {
    let mut items = engine::tools::definitions()
        .into_iter()
        .filter_map(|definition| {
            let function = definition.get("function")?;
            let name = function.get("name")?.as_str()?.to_string();
            Some(json!({
                "name": name,
                "description": function.get("description"),
                "parameters": function.get("parameters"),
                "approval": engine::tools::requires_approval(&name),
                "source": "builtin",
            }))
        })
        .collect::<Vec<_>>();

    for tool in crate::integrations::registry::native_external_tools(&state).await {
        items.push(json!({"name":tool.name,"description":tool.description,"parameters":tool.schema,
            "approval":crate::integrations::registry::tool_requires_approval(&state,&tool.name),"source":"external"}));
    }
    Json(json!(items))
}

pub async fn mcp_runtime() -> Json<Value> { Json(json!({"available":cfg!(feature="legacy-mcp"),"legacy":true})) }

pub async fn mcp_presets() -> Json<Value> {
    // Filesystem, git, memory and shell are native Rust tools. Do not push
    // third-party npm MCP servers for capabilities the engine already owns.
    Json(json!([]))
}

pub async fn mcp_discover(State(state): State<AppState>) -> Json<Value> {
    let (tools, failures) = crate::integrations::mcp::tools_with_errors(&state).await;
    let mut items = tools
        .into_iter()
        .into_iter()
        .map(|tool| {
            let qualified = tool.qualified();
            json!({
                "mcpId":tool.server_id,
                "server": tool.server_name,
                "name": qualified,
                "tool": tool.tool,
                "description": tool.description,
                "parameters": tool.schema,
                "approval": crate::integrations::mcp::requires_approval(&state, &qualified),
            })
        })
        .collect::<Vec<_>>();
    items.extend(failures);
    Json(json!(items))
}

fn skill_as_markdown(skill:&Value)->Option<(String,String)>{
    let original=skill["instructions"].as_str()?.trim_start_matches('\u{feff}');
    if original.trim().is_empty(){return None}
    let name=skill["name"].as_str().unwrap_or("Skill");
    let mut slug=String::new();
    for ch in name.chars().take(100){
        if ch.is_ascii_alphanumeric(){slug.push(ch.to_ascii_lowercase())}
        else if !slug.ends_with('-'){slug.push('-')}
    }
    let slug=slug.trim_matches('-');
    let slug=if slug.is_empty(){"skill".to_owned()}else{slug.chars().take(64).collect()};
    // Preserve source frontmatter and complete instructions verbatim. Records
    // created in the editor have no frontmatter and need portable metadata.
    let markdown=if original.starts_with("---\n") || original.starts_with("---\r\n"){
        original.to_owned()
    }else{
        let description=skill["description"].as_str()
            .filter(|text|!text.trim().is_empty())
            .unwrap_or(name);
        format!("---\nname: {}\ndescription: {}\n---\n\n{}\n",
            serde_json::to_string(&slug).ok()?,
            serde_json::to_string(description).ok()?,
            original)
    };
    Some((slug,markdown))
}

pub async fn export_skill(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let Some(skill)=state.store.get("skill",&id) else {
        return error(StatusCode::NOT_FOUND,"스킬을 찾을 수 없습니다.");
    };
    let Some((slug,markdown))=skill_as_markdown(&skill) else {
        return error(StatusCode::BAD_REQUEST,"스킬 지시문이 없습니다.");
    };
    let mut response=markdown.into_response();
    response.headers_mut().insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static("text/markdown; charset=utf-8"));
    // The ASCII-only slug also prevents Content-Disposition header injection.
    if let Ok(disposition)=axum::http::HeaderValue::from_str(
        &format!("attachment; filename=\"{slug}.md\"")){
        response.headers_mut().insert(axum::http::header::CONTENT_DISPOSITION,disposition);
    }
    response
}

#[cfg(test)]
mod skill_export_tests {
    use super::*;
    #[test]
    fn exports_editor_skills_as_real_portable_markdown() {
        let source=json!({"name":"Review & Audit","description":"Check: regressions\nStep 2",
            "instructions":"Verify code changes.\nThen validate."});
        let (filename,body)=skill_as_markdown(&source).unwrap();
        assert_eq!(filename,"review-audit");
        assert!(body.starts_with("---\nname: \"review-audit\"\ndescription: "));
        assert!(body.contains("Check: regressions"));
        assert!(body.ends_with("Verify code changes.\nThen validate.\n"));
        assert!(!body.contains("\"enabled\""));
    }
    #[test]
    fn preserves_external_skill_frontmatter_and_rejects_empty_skill() {
        let text="---\nname: original\ndescription: Existing metadata\n---\nLong instructions.";
        let (_,body)=skill_as_markdown(&json!({"name":"Original","instructions":text})).unwrap();
        assert_eq!(body,text);
        assert!(skill_as_markdown(&json!({"name":"empty","instructions":"   "})).is_none());
        let (slug,body)=skill_as_markdown(&json!({"name":"검토","instructions":"내용"})).unwrap();
        assert_eq!(slug,"skill");
        assert!(body.contains("내용"));
    }
}

// Scanning Claude plugin caches and other installed Skills can touch
// thousands of filesystem entries. Never occupy an async HTTP reactor with
// that synchronous walk and metadata decoding.
pub async fn skill_catalog(State(state): State<AppState>) -> Response {
    match tokio::task::spawn_blocking(move ||
        crate::integrations::skills::catalog::catalog(&state)).await {
        Ok(catalog) => Json(catalog).into_response(),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR,"스킬 카탈로그를 읽지 못했습니다."),
    }
}

pub async fn skill_catalog_meta(State(state): State<AppState>) -> Json<Value> {
    Json(json!({
        "roots": crate::integrations::skills::catalog::roots(&state).into_iter().map(|(source, path)| json!({
            "source": source,
            "path": path.to_string_lossy(),
        })).collect::<Vec<_>>(),
    }))
}

pub async fn import_skill(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let id = body.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
    // File copy, hashing and rollback stay synchronous/serialized inside the
    // catalog. The request awaits a blocking worker, not the HTTP reactor.
    match tokio::task::spawn_blocking(move ||
        crate::integrations::skills::catalog::import(&state,&id)).await {
        Ok(Ok(record)) => Json(record).into_response(),
        Ok(Err(message)) => error(StatusCode::BAD_REQUEST, &message),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR,"스킬 가져오기 작업이 중단되었습니다."),
    }
}

pub async fn import_skill_repo(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let repo = body
        .get("repo")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    match crate::integrations::skills::catalog::import_repo(&state, repo).await {
        Ok(result) => Json(result).into_response(),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

// Only project launchable, pinned packages. A manifest that declares
// additional arguments, environment or integrity requirements needs manual
// configuration; never silently drop those requirements.
fn registry_package(package: &Value) -> Option<(&str, &str, &str)> {
    let registry = package.get("registryType").or_else(||package.get("registry_type"))?.as_str()?;
    let name = package.get("identifier")?.as_str()?;
    let version = package.get("version")?.as_str()?;
    let (runner, base) = match registry {
        "npm" => ("npx", "https://registry.npmjs.org"),
        "pypi" => ("uvx", "https://pypi.org"),
        _ => return None,
    };
    if package.pointer("/transport/type").and_then(Value::as_str) != Some("stdio")
        || package.get("runtimeHint").is_some_and(|v| v.as_str() != Some(runner))
        || package.get("registryBaseUrl").is_some_and(|v| v.as_str().map(|s|s.trim_end_matches('/')) != Some(base))
        || ["runtimeArguments","packageArguments","environmentVariables"].iter().any(|key|
            package.get(*key).is_some_and(|v| !v.as_array().is_some_and(Vec::is_empty)))
        || package.get("fileSha256").is_some()
    { return None; }
    let part = |s: &str| !s.is_empty() && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b,b'-'|b'_'|b'.'));
    let name_ok = if registry == "npm" {
        if let Some(scoped) = name.strip_prefix('@') {
            scoped.split_once('/').is_some_and(|(scope, package)| part(scope) && part(package))
        } else { part(name) }
    } else { part(name) };
    if !name_ok || name.len() > 214 || version.len() > 100
        || !version.as_bytes().first().is_some_and(u8::is_ascii_digit)
        || !version.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b,b'.'|b'-'|b'+'|b'!'))
    { return None; }
    // npm dist-tags, ranges and shorthand major/minor releases are not pins.
    if registry == "npm" {
        let core = version.split(['-','+']).next()?;
        let parts = core.split('.').collect::<Vec<_>>();
        if parts.len() != 3 || parts.iter().any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) {
            return None;
        }
    }
    Some((registry,name,version))
}

#[cfg(test)]
mod registry_package_tests {
    use super::*;
    #[test]
    fn only_pinned_simple_stdio_packages_are_projected() {
        let mut npm = json!({"registryType":"npm","identifier":"@scope/server","version":"1.2.3","transport":{"type":"stdio"}});
        assert_eq!(registry_package(&npm),Some(("npm","@scope/server","1.2.3")));
        for bad in ["latest","1","1.2","^1.2.3","1.2.3;echo"] {
            npm["version"]=json!(bad);
            assert!(registry_package(&npm).is_none(),"{bad}");
        }
        npm["version"]=json!("1.2.3");
        npm["environmentVariables"]=json!([{"name":"API_KEY","isRequired":true}]);
        assert!(registry_package(&npm).is_none());
        let mut py=json!({"registryType":"pypi","identifier":"mcp-server","version":"2.0.1","transport":{"type":"stdio"}});
        assert_eq!(registry_package(&py),Some(("pypi","mcp-server","2.0.1")));
        py["runtimeArguments"]=json!([{"type":"positional","value":"unreviewed"}]);
        assert!(registry_package(&py).is_none());
        py["runtimeArguments"]=json!([]);
        py["fileSha256"]=json!("unverified");
        assert!(registry_package(&py).is_none());
    }
}

async fn mcp_registry_page(client:&reqwest::Client,search:&str)->Result<Value,String>{
    let mut endpoint=reqwest::Url::parse("https://registry.modelcontextprotocol.io/v0.1/servers").map_err(|e|e.to_string())?;
    if !search.trim().is_empty(){endpoint.query_pairs_mut().append_pair("search",search);}
    endpoint.query_pairs_mut().append_pair("version","latest").append_pair("limit","60");
    let response=client.get(endpoint).send().await.map_err(|e|e.to_string())?;
    if !response.status().is_success(){return Err(format!("MCP registry HTTP {}",response.status()))}
    crate::integrations::network::read_bounded_json(response,4*1024*1024,"MCP registry catalog").await
}
fn mcp_registry_cards(value:&Value)->Vec<Value>{
    let mut seen = std::collections::HashSet::new();
    let items = value
        .get("servers")
        .and_then(|value| value.as_array())
        .map(|servers| {
            servers
                .iter()
                .filter_map(|entry| {
                    let server = entry.get("server").unwrap_or(entry);
                    let name = server.get("name").and_then(|value| value.as_str())?;
                    if !seen.insert(name.to_string()) {
                        return None;
                    }
                    let package = server.get("packages")
                        .and_then(Value::as_array)
                        .and_then(|items| items.iter().find_map(registry_package));
                    let remote = server
                        .get("remotes")
                        .and_then(|value| value.as_array())
                        .and_then(|items| {
                            items.iter().find(|remote| {
                                remote["type"]=="streamable-http"
                                    && remote.get("headers").is_none_or(|v|v.as_array().is_some_and(Vec::is_empty))
                                    && remote.get("url").and_then(Value::as_str).is_some_and(|url|
                                        !url.contains(['{','}']) && reqwest::Url::parse(url).is_ok_and(|u|
                                            u.scheme()=="https"&&u.host_str().is_some()&&u.username().is_empty()&&u.password().is_none()&&u.fragment().is_none()))
                            })
                        });
                    Some(json!({
                        "name": name,
                        "description": server.get("description"),
                        "repository": server.get("repository").and_then(|v| v.get("url")),
                        "packageName": package.as_ref().map(|p| p.1),
                        "packageVersion": package.as_ref().map(|p| p.2),
                        "packageRegistry": package.as_ref().map(|p| p.0),
                        "url": remote.and_then(|remote| remote.get("url")),
                    }))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    items
}
fn github_repository(url:&str)->Option<String>{
    let u=reqwest::Url::parse(url).ok()?;
    if u.scheme()!="https"||u.host_str()!=Some("github.com")||!u.username().is_empty()||u.password().is_some()||u.port().is_some(){return None}
    let name=u.path().trim_matches('/').trim_end_matches(".git");
    let mut parts=name.split('/');
    let valid=|p:&str|!p.is_empty()&&p.len()<=100&&p.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'-'|b'_'|b'.'));
    if !parts.next().is_some_and(valid)||!parts.next().is_some_and(valid)||parts.next().is_some(){return None}
    Some(name.to_ascii_lowercase())
}
// Only official registry entries whose repository matches GitHub's live
// result receive a star count. Popular but unregistered code is never made
// executable merely because its repository has stars.
async fn popular_mcp(client:&reqwest::Client)->Vec<Value>{
    let Ok(mut url)=reqwest::Url::parse("https://api.github.com/search/repositories")else{return vec![]};
    url.query_pairs_mut().append_pair("q","topic:mcp-server archived:false fork:false").append_pair("sort","stars").append_pair("order","desc").append_pair("per_page","12");
    let Ok(response)=client.get(url).send().await else{return vec![]};
    if !response.status().is_success(){return vec![]}
    let Ok(value)=crate::integrations::network::read_bounded_json(response,2*1024*1024,"MCP popularity").await else{return vec![]};
    let mut tasks=tokio::task::JoinSet::new();
    for row in value["items"].as_array().into_iter().flatten().take(12){
        let Some(repo)=row["html_url"].as_str().and_then(github_repository)else{continue};
        let Some(stars)=row["stargazers_count"].as_u64()else{continue};
        let client=client.clone();
        tasks.spawn(async move{
            let term=repo.rsplit('/').next().unwrap_or(&repo);
            let Ok(page)=mcp_registry_page(&client,term).await else{return vec![]};
            let mut cards=mcp_registry_cards(&page);
            cards.retain(|v|v["repository"].as_str().and_then(github_repository).as_deref()==Some(repo.as_str()));
            for v in &mut cards{v["stars"]=json!(stars);}
            cards
        });
    }
    let mut items=Vec::new();
    while let Some(result)=tasks.join_next().await{if let Ok(cards)=result{items.extend(cards)}}
    items.sort_by(|a,b|b["stars"].as_u64().cmp(&a["stars"].as_u64()).then_with(||a["name"].as_str().cmp(&b["name"].as_str())));
    items
}
pub async fn mcp_catalog(Query(query): Query<HashMap<String, String>>) -> Response {
    const SUPER_MCP_PACKAGE: &str = "super-mcp-router";
    let super_mcp = json!({"name":"Super MCP Router","description":"Mindstone Super MCP: aggregates configured MCP servers and loads tool schemas on demand.","packageName":SUPER_MCP_PACKAGE,"packageVersion":"2.9.4","publisher":"mindstone","official":true});
    let search=query.get("q").map(String::as_str).unwrap_or("").trim();
    let normalized=search.to_lowercase().replace(['-','_']," ");let wants_super=normalized.is_empty()||["super","mcp","router","mindstone"].iter().any(|word|normalized.contains(word));
    if search.len()>160||search.chars().any(char::is_control){return error(StatusCode::BAD_REQUEST,"Invalid MCP registry query")}
    let client=match reqwest::Client::builder().user_agent("DOMINION-MCP-catalog/1").timeout(Duration::from_secs(8)).redirect(reqwest::redirect::Policy::none()).build(){
        Ok(client)=>client,Err(e)=>return error(StatusCode::INTERNAL_SERVER_ERROR,&e.to_string())
    };
    let (page,mut items)=if search.is_empty(){
        tokio::join!(mcp_registry_page(&client,search),async{tokio::time::timeout(Duration::from_secs(9),popular_mcp(&client)).await.unwrap_or_default()})
    }else{(mcp_registry_page(&client,search).await,vec![])};
    match page{
        Ok(v)=>items.extend(mcp_registry_cards(&v)),
        Err(e) if items.is_empty()&&!wants_super=>return error(StatusCode::BAD_GATEWAY,&e),
        Err(_)=>{}
    }
    let mut seen=std::collections::HashSet::new();
    items.retain(|v|v["name"].as_str().is_some_and(|n|seen.insert(n.to_owned())));
    let mut items=items;
    if wants_super {
        items.retain(|item|item["packageName"]!=SUPER_MCP_PACKAGE);
        items.insert(0,super_mcp);
    }
    Json(json!(items)).into_response()
}
#[cfg(test)]
mod mcp_popularity_tests{
    use super::*;
    #[test] fn repository_identity_is_exact(){
        assert_eq!(github_repository("https://github.com/Owner/Repo.git").as_deref(),Some("owner/repo"));
        for url in ["https://github.com.evil.test/a/b","https://github.com/a/b/tree/main","https://user@github.com/a/b","http://github.com/a/b"]{assert!(github_repository(url).is_none());}
    }
}

/// Runtime toggles for optional extensions. The UI treats this as a replaceable
/// policy object, so a partial map merges and an empty map restores defaults.
pub async fn runtime_extensions(State(state): State<AppState>) -> Json<Value> {
    let configured = stored_extensions(&state);
    Json(json!({
        "enabled": configured,
        "configured": configured,
        "runtime": "optional-extensions-v1"
    }))
}

pub async fn set_runtime_extensions(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let Some(patch) = body.as_object() else {
        return error(StatusCode::BAD_REQUEST, "설정 형식이 올바르지 않습니다.");
    };
    let mut configured = stored_extensions(&state);
    if patch.is_empty() {
        configured = json!({});
    } else {
        for (key, value) in patch {
            if let Some(on) = value.as_bool() {
                configured[key] = json!(on);
            }
        }
    }
    if state
        .store
        .put(
            "extension_policy",
            &json!({"id":"default","extensions":configured}),
        )
        .is_none()
    {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "설정을 저장하지 못했습니다.");
    }
    Json(json!({
        "enabled": configured,
        "configured": configured,
        "runtime": "optional-extensions-v1"
    }))
    .into_response()
}

fn stored_extensions(state: &AppState) -> Value {
    state
        .store
        .get("extension_policy", "default")
        .and_then(|record| record.get("extensions").cloned())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}
