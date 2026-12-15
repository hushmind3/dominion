//! Workspace file tools: path resolution with escape rejection,
//! observed reads, search, and checked writes.
use super::ToolContext;
#[cfg(test)]
use super::definitions;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};

pub(crate) fn required_arg(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(|value| value.as_str())
        .map(str::to_string)
        .ok_or_else(|| format!("Missing argument: {key}"))
}

pub(crate) fn string_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|value| value.as_str())
}

pub const WORKSPACE_ESCAPE: &str = "Path escapes the workspace";

/// Reject `..` traversal and symlink escapes for workspace-scoped tools.
pub(crate) fn resolve_workspace(workspace: &Path, relative: &str) -> Result<PathBuf, String> {
    let base = canonical_target(workspace).map_err(|error| error.to_string())?;
    let candidate = Path::new(relative);
    if candidate
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(WORKSPACE_ESCAPE.into());
    }
    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        base.join(candidate)
    };
    let resolved = canonical_target(&joined).map_err(|error| error.to_string())?;
    if !resolved.starts_with(&base) {
        return Err(WORKSPACE_ESCAPE.into());
    }
    Ok(resolved)
}

/// Resolve existing ancestors even when the final file has not been created.
pub(crate) fn canonical_target(path: &Path) -> std::io::Result<PathBuf> {
    match path.canonicalize() {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if std::fs::symlink_metadata(path).is_ok() {
                return Err(error);
            }
            let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
                return Err(error);
            };
            let parent = if parent.as_os_str().is_empty() {
                Path::new(".")
            } else {
                parent
            };
            Ok(canonical_target(parent)?.join(name))
        }
        Err(error) => Err(error),
    }
}

pub(crate) async fn list_dir(path: &Path) -> Result<Value, String> {
    let mut entries = Vec::new();
    let mut reader = tokio::fs::read_dir(path)
        .await
        .map_err(|error| format!("{}: {error}", path.display()))?;
    while let Ok(Some(entry)) = reader.next_entry().await {
        let metadata = entry.metadata().await.ok();
        entries.push(json!({
            "name": entry.file_name().to_string_lossy(),
            "path": entry.path().to_string_lossy(),
            "type": if metadata.as_ref().map(|m| m.is_dir()).unwrap_or(false) { "dir" } else { "file" },
            "size": metadata.as_ref().map(|m| m.len()).unwrap_or(0),
        }));
    }
    entries.sort_by(|a, b| {
        a["name"]
            .as_str()
            .unwrap_or("")
            .cmp(b["name"].as_str().unwrap_or(""))
    });
    Ok(json!({ "path": path.to_string_lossy(), "entries": entries }))
}

/// Page the provider-visible content, preserving full-source observations.
/// UTF-8 character offsets also work for minified one-line source files.
pub(crate) fn page_read(mut result: Value, args: &Value) -> Value {
    let Some(source)=result["content"].as_str() else {return result;};
    let total=source.chars().count();
    let start=usize::try_from(args["offset"].as_u64().unwrap_or(0)).unwrap_or(usize::MAX).min(total);
    let limit=args["maxChars"].as_u64().unwrap_or(8000).clamp(1,16000) as usize;
    if start==0 && total<=limit {return result;}
    let content=source.chars().skip(start).take(limit).collect::<String>();
    let end=start+content.chars().count();
    let digest=format!("{:x}",Sha256::digest(source.as_bytes()));
    result["content"]=json!(content);
    result["sourceSha256"]=json!(digest);
    result["partial"]=json!(true);
    result["offset"]=json!(start);
    result["totalChars"]=json!(total);
    result["nextOffset"]=if end<total {json!(end)} else {Value::Null};
    result
}

#[cfg(test)]
mod read_page_tests {
    use super::*;
    #[test]
    fn visible_read_contract_explains_partial_pages_and_continuation() {
        for name in ["workspace_read","file_read"] {
            let definitions=definitions();
            let tool=definitions.iter().find(|tool|tool["function"]["name"]==name).unwrap();
            assert!(tool["function"]["description"].as_str().unwrap().contains("nextOffset"));
            assert_eq!(tool["function"]["parameters"]["properties"]["maxChars"]["maximum"],16000);
        }
    }
    #[test]
    fn large_unicode_source_is_bounded_and_can_be_reassembled_without_loss() {
        let text="가🙂a".repeat(12000);
        let original=json!({"path":"example.txt","content":text,
            "fileObservation":{"sha256":"full-file-observation"}});
        let digest=format!("{:x}",Sha256::digest(text.as_bytes()));
        let mut restored=String::new();let mut offset=0;
        loop {
            let page=page_read(original.clone(),&json!({"offset":offset}));
            let content=page["content"].as_str().unwrap();
            assert!(content.chars().count()<=8000);
            assert_eq!(page["sourceSha256"],digest);
            assert_eq!(page["fileObservation"],original["fileObservation"]);
            restored.push_str(content);
            let Some(next)=page["nextOffset"].as_u64() else {break};
            assert!(next>offset);offset=next;
        }
        assert_eq!(restored,text);
        let capped=page_read(original,&json!({"maxChars":999999}));
        assert_eq!(capped["content"].as_str().unwrap().chars().count(),16000);
    }
}

pub(crate) async fn read_text(path: &Path) -> Result<Value, String> {
    let metadata = tokio::fs::metadata(path)
        .await
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if !metadata.is_file() {
        return Err("Target is not a regular file".into());
    }
    if metadata.len() > 1_500_000 {
        return Err("File is larger than 1.5 MB".into());
    }
    let text = tokio::fs::read_to_string(path)
        .await
        .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(json!({ "path": path.to_string_lossy(), "content": text }))
}

pub(crate) fn preflight_policy(ctx: &ToolContext<'_>, path: &Path, run_id: &str) -> Option<Value> {
    let run = ctx.store.get(crate::kinds::execution::EXECUTION, run_id)?;
    let policy = &run["preflightPolicy"];
    (crate::engine::policy::is_preflight_kernel(&policy["parameters"]["kernel"])
        && policy["targetPath"].as_str().is_none_or(|target| {
            let target = Path::new(target);
            path == target || canonical_target(path).is_ok_and(|path| path == target)
        }))
        .then(|| policy.clone())
}

pub(crate) async fn observed_read(ctx: &ToolContext<'_>, path: &Path, run_id: &str) -> Result<Value, String> {
    if preflight_policy(ctx, path, run_id).is_none() {
        return read_text(path).await;
    }
    let canonical = tokio::fs::canonicalize(path)
        .await
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let mut result = read_text(&canonical).await?;
    result["path"] = json!(path.to_string_lossy());
    let text = result["content"].as_str().unwrap_or_default();
    result["fileObservation"] = json!({
        "path": canonical.to_string_lossy(),
        "sha256": format!("{:x}", Sha256::digest(text.as_bytes())),
    });
    Ok(result)
}

pub(crate) fn search_code_index(
    ctx: &ToolContext<'_>,
    query: &str,
    limit: usize,
) -> Result<Value, String> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Err("code_search query는 비어 있을 수 없습니다.".into());
    }
    // Search the current workspace's persisted code index.
    let meta=match crate::engine::code_index::get(ctx.state,ctx.workspace){
        Some(meta)=>meta,
        None=>crate::engine::code_index::refresh(ctx.state,ctx.workspace)?,
    };
    let index_id = meta["id"].as_str().unwrap_or("");
    let terms=needle.split_whitespace().map(|term|term.trim_matches(['`','\"','\'','(',')',',']))
        .filter(|term|!term.is_empty() && !matches!(*term,"fn"|"pub"|"async"|"struct"|"enum"))
        .collect::<Vec<_>>();
    let score=|value:&str|{
        let value=value.to_lowercase();
        if value==needle {1000} else {
            u64::from(value.contains(&needle))*200 + terms.iter().map(|term|
                if value==*term {100} else {u64::from(value.contains(term))*20}).sum::<u64>()
        }
    };
    let mut matches=Vec::new();
    for file in ctx.store.all(crate::kinds::infrastructure::CODEX_INDEX_FILE) {
        if file["indexId"].as_str()!=Some(index_id) {continue;}
        let path=file["path"].as_str().unwrap_or("");
        // Deleted/renamed runtime files may remain in an older SQLite index.
        // A cached symbol is navigation data, not evidence its source exists.
        if !resolve_workspace(ctx.workspace,path).is_ok_and(|path|path.is_file()){continue;}
        let rank=score(path);
        if rank>0 {matches.push((rank,json!({"path":path,"kind":"file","name":path,"line":1})));}
        for symbol in file["symbols"].as_array().into_iter().flatten() {
            let name=symbol["name"].as_str().unwrap_or("");let rank=score(name);
            if rank==0 {continue;}
            matches.push((rank,json!({"path":path,"kind":symbol["kind"],"name":name,"line":symbol["line"]})));
        }
    }
    // Literal diagnostics and field names often are not symbol names. Search
    // the actual workspace bytes when the index has no navigation hit.
    if matches.is_empty() {
        for file in ctx.store.all(crate::kinds::infrastructure::CODEX_INDEX_FILE) {
            if file["indexId"].as_str()!=Some(index_id) {continue;}
            let Some(path)=file["path"].as_str() else {continue;};
            let Ok(full)=resolve_workspace(ctx.workspace,path) else {continue;};
            let Ok(content)=std::fs::read_to_string(full) else {continue;};
            for (index,line) in content.lines().enumerate().filter(|(_,line)|line.to_lowercase().contains(&needle)).take(limit) {
                matches.push((100,json!({"path":path,"kind":"literal","line":index+1,
                    "name":line.trim().chars().take(180).collect::<String>()})));
            }
        }
    }
    matches.sort_by(|(a,left),(b,right)|b.cmp(a)
        .then_with(||left["path"].as_str().cmp(&right["path"].as_str()))
        .then_with(||left["line"].as_u64().cmp(&right["line"].as_u64())));
    matches.dedup_by(|(_,a),(_,b)|a==b);
    matches.truncate(limit);
    let matches=matches.into_iter().map(|(_,row)|row).collect::<Vec<_>>();
    Ok(json!({"query":query,"indexId":index_id,"indexedFiles":meta["files"],"matchCount":matches.len(),"matches":matches}))
}

pub(crate) async fn replace_text(
    ctx: &ToolContext<'_>,
    path: &Path,
    old_text: &str,
    new_text: &str,
    expected_sha256: Option<&str>,
    run_id: &str,
) -> Result<Value, String> {
    if old_text.is_empty() {
        return Err("oldText는 비어 있을 수 없습니다.".into());
    }
    let text = tokio::fs::read_to_string(path)
        .await
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let occurrences = text.matches(old_text).count();
    if occurrences != 1 {
        return Ok(json!({
            "error": "oldText가 파일 안에서 정확히 한 번만 나타나야 합니다.",
            "occurrences": occurrences,
            "path": path.to_string_lossy(),
        }));
    }
    let updated = text.replacen(old_text, new_text, 1);
    let mut result = checked_write(ctx, path, &updated, run_id, true, expected_sha256).await?;
    result["replaced"] = json!(true);
    result["replacedChars"] = json!(old_text.chars().count());
    if result["written"] == true { result["postSha256"] = json!(format!("{:x}",Sha256::digest(updated.as_bytes()))); }
    Ok(result)
}

/// A token-efficient edit path: the model emits changed lines, not a second
/// copy of source text already returned by workspace_read_range. The frozen
/// file digest is checked both before assembling the patch and again under
/// the regular per-file write lock, so concurrent edits cannot be lost.
pub(crate) async fn replace_range(
    ctx: &ToolContext<'_>, path: &Path, start: u64, end: u64,
    new_text: &str, expected_sha256: &str, run_id: &str,
) -> Result<Value, String> {
    if start == 0 || end < start || end.saturating_sub(start) >= 120 {
        return Err("Replace range must contain 1-120 inclusive source lines".into());
    }
    if expected_sha256.len() != 64
        || !expected_sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("expectedSha256 must be the sourceSha256 from workspace_read_range".into());
    }
    if new_text.len() > 64_000 {
        return Err("Replacement is larger than the source edit limit".into());
    }
    let source = tokio::fs::read_to_string(path)
        .await.map_err(|error| format!("{}: {error}", path.display()))?;
    let digest = format!("{:x}", Sha256::digest(source.as_bytes()));
    if digest != expected_sha256 {
        return Ok(json!({"error":"Source changed since the observed range",
            "staleVersion":true, "expectedSha256":expected_sha256,
            "observedSha256":digest, "path":path.to_string_lossy()}));
    }
    let lines = source.split_inclusive('\n').collect::<Vec<_>>();
    let from = (start - 1) as usize;
    let to = end as usize;
    if to > lines.len() {
        return Err(format!("Line range {start}..{end} exceeds {} lines; read a valid range first", lines.len()));
    }
    let before = lines[..from].iter().map(|part| part.len()).sum::<usize>();
    let after = lines[..to].iter().map(|part| part.len()).sum::<usize>();
    let old = &source[before..after];
    let mut replacement = new_text.to_string();
    if !replacement.is_empty() && old.ends_with("\r\n") && !replacement.ends_with('\n') {
        replacement.push_str("\r\n");
    } else if !replacement.is_empty() && old.ends_with('\n') && !replacement.ends_with('\n') {
        replacement.push('\n');
    }
    let updated = format!("{}{}{}", &source[..before], replacement, &source[after..]);
    if updated == source {
        return Ok(json!({"path":path.to_string_lossy(), "written":false, "unchanged":true}));
    }
    let mut result = checked_write(ctx, path, &updated, run_id, true, Some(expected_sha256)).await?;
    if result["written"] == true {
        result["replaced"] = json!(true);
        result["replacedLines"] = json!(end-start+1);
        result["postSha256"] = json!(format!("{:x}",Sha256::digest(updated.as_bytes())));
    }
    Ok(result)
}

pub(crate) fn mutation_lock(state:&crate::state::AppState,path:&Path)->std::sync::Arc<tokio::sync::Mutex<()>>{
    let canonical=canonical_target(path).unwrap_or_else(|_|path.to_owned());
    let mut locks=state.file_mutations.lock().unwrap();
    locks.retain(|_,lock|lock.strong_count()!=0);
    if let Some(lock)=locks.get(&canonical).and_then(std::sync::Weak::upgrade){return lock;}
    let lock=std::sync::Arc::new(tokio::sync::Mutex::new(()));
    locks.insert(canonical,std::sync::Arc::downgrade(&lock));lock
}

pub(crate) async fn checked_write(
    ctx: &ToolContext<'_>,
    path: &Path,
    content: &str,
    run_id: &str,
    workspace_write: bool,
    expected_sha256: Option<&str>,
) -> Result<Value, String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let policy = preflight_policy(ctx, path, run_id);
    let canonical = canonical_target(path);
    let lock_path = match &canonical {
        Ok(path) => path.as_path(),
        Err(error) if policy.is_some() => return Err(error.to_string()),
        Err(_) => path,
    };
    let lock=mutation_lock(ctx.state,lock_path);
    let _guard = lock.lock().await;
    let Some(policy) = policy else {
        // Even without the opt-in guard, a caller that supplies a frozen
        // version gets a compare-before-write under the same per-file lock.
        let Some(expected) = expected_sha256 else {
            return write_text(path, content).await;
        };
        let canonical = canonical.map_err(|error| error.to_string())?;
        let bytes = match tokio::fs::read(&canonical).await {
            Ok(bytes) => bytes,
            Err(error) => {
                return Ok(json!({
                    "error": format!("파일을 다시 읽지 못했습니다: {error}"),
                    "staleVersion": true,
                    "expectedSha256": expected,
                }))
            }
        };
        let observed = format!("{:x}", Sha256::digest(&bytes));
        if observed != expected {
            return Ok(json!({
                "error": "파일이 읽은 뒤 변경되었습니다. 다시 읽고 판단하세요.",
                "staleVersion": true,
                "expectedSha256": expected,
                "observedSha256": observed,
                "path": path.to_string_lossy(),
            }));
        }
        tokio::fs::write(&canonical, content)
            .await
            .map_err(|error| format!("{}: {error}", path.display()))?;
        return Ok(json!({
            "path": path.to_string_lossy(),
            "bytes": content.len(),
            "written": true,
            "conditionalSha256": observed,
        }));
    };
    let canonical = canonical.map_err(|error| error.to_string())?;
    let blocked = |reason: &str| {
        json!({"error": format!("Preflight: {reason}. Read this exact file with workspace_read or file_read, then retry with its current content."),
            "preflightBlocked": true, "preflightRevision": policy["revision"]})
    };
    let target = canonical.to_string_lossy();
    let operations = ctx.store.execution_operations(run_id)?;
    let previous = operations.iter().rev().find(|operation| {
        (operation["status"] == "completed" || operation["result"]["preflightBlocked"] == true)
            && (operation["fileObservation"]["path"].as_str() == Some(target.as_ref())
                || operation["result"]["preflightPath"].as_str() == Some(target.as_ref()))
    });
    let metadata = match tokio::fs::metadata(&canonical).await {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if previous.is_some() {
                return Ok(blocked("the previously observed target disappeared"));
            }
            if let Some(parent) = canonical
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                tokio::fs::create_dir_all(parent)
                    .await
                    .map_err(|error| error.to_string())?;
            }
            // An absent target can be created, but must not overwrite a file
            // that appeared between the probe and the open.
            let mut file = match tokio::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&canonical)
                .await
            {
                Ok(file) => file,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    return Ok(blocked("the target now exists"));
                }
                Err(error) => return Err(error.to_string()),
            };
            file.write_all(content.as_bytes())
                .await
                .map_err(|error| error.to_string())?;
            file.flush().await.map_err(|error| error.to_string())?;
            return Ok(
                json!({"path": path.to_string_lossy(), "bytes": content.len(), "written": true,
                "preflightPath": target}),
            );
        }
        Err(error) => return Err(error.to_string()),
    };
    if !metadata.is_file() {
        return Err("Preflight target is not a regular file".into());
    }
    let revision = previous.and_then(|operation| operation["fileObservation"]["sha256"].as_str());
    let inline_observation = workspace_write
        && policy["parameters"]["kernel"] == crate::engine::preflight_fixture::GUARD_KERNEL
        && metadata.len() <= 16 * 1024;
    if revision.is_none() && !inline_observation {
        return Ok(blocked("there is no successful read of the existing target in this run"));
    }
    let mut file = tokio::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&canonical)
        .await
        .map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    let read_limit = if revision.is_none() { 16 * 1024 + 1 } else { 1_500_001 };
    (&mut file)
        .take(read_limit)
        .read_to_end(&mut bytes)
        .await
        .map_err(|error| error.to_string())?;
    let observed = format!("{:x}", Sha256::digest(&bytes));
    if bytes.len() > 1_500_000 || revision != Some(observed.as_str()) {
        let mut result = blocked(if revision.is_some() {
            "the target changed after the read"
        } else {
            "there is no successful read of the existing target in this run"
        });
        if inline_observation && bytes.len() <= 16 * 1024 {
            if let Ok(text) = std::str::from_utf8(&bytes) {
                result["error"] = json!("Preflight: write skipped. The current file is below. Apply only the requested change and retry this write using the same path.");
                result["currentContent"] = json!(text);
                result["fileObservation"] = json!({"path":target,"sha256":observed});
            }
        }
        return Ok(result);
    }
    if let Some(expected) = expected_sha256 {
        if expected != observed {
            let mut result = blocked("the target changed after the frozen version");
            result["staleVersion"] = json!(true);
            result["expectedSha256"] = json!(expected);
            result["observedSha256"] = json!(observed);
            return Ok(result);
        }
    }
    use tokio::io::AsyncSeekExt;
    file.rewind().await.map_err(|error| error.to_string())?;
    file.write_all(content.as_bytes())
        .await
        .map_err(|error| error.to_string())?;
    file.flush().await.map_err(|error| error.to_string())?;
    file.set_len(content.len() as u64)
        .await
        .map_err(|error| error.to_string())?;
    Ok(
        json!({"path": path.to_string_lossy(), "bytes": content.len(), "written": true,
        "preflightRevision": policy["revision"], "preflightPath": target, "observedSha256": observed}),
    )
}

pub(crate) async fn write_text(path: &Path, content: &str) -> Result<Value, String> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| error.to_string())?;
    }
    tokio::fs::write(path, content)
        .await
        .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(json!({
        "path": path.to_string_lossy(),
        "bytes": content.len(),
        "written": true
    }))
}
