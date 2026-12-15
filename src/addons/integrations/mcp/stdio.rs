//! MCP stdio transport and contract.
use super::*;

/// Parent variables a stdio MCP server may inherit. Everything else —
/// API keys, cloud credentials, Dominion's own tokens — stays out of the
/// child. A compromised or curious server must not find the owner's whole
/// environment in `process.env`. Servers get their declared `env` on top.
const ENV_ALLOWLIST: &[&str] = &[
    "PATH", "HOME", "USER", "LOGNAME", "LANG", "LC_ALL", "TERM",
    // Windows process basics; harmless where unset.
    "SystemRoot", "windir", "USERPROFILE", "APPDATA", "LOCALAPPDATA",
    "ComSpec", "PATHEXT", "TEMP", "TMP",
];

/// Build the exact child environment: allowlisted parent variables, a
/// per-server TMPDIR, then the server's declared env. Pure for testing —
/// the canary test proves unlisted parent secrets never cross.
fn child_env(
    parent: &[(String, String)],
    declared: Option<&serde_json::Map<String, Value>>,
    tmpdir: &Path,
) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = parent
        .iter()
        .filter(|(key, _)| ENV_ALLOWLIST.contains(&key.as_str()))
        .cloned()
        .collect();
    env.retain(|(key, _)| key != "TMPDIR");
    env.push(("TMPDIR".into(), tmpdir.to_string_lossy().into_owned()));
    if let Some(declared) = declared {
        for (key, value) in declared {
            if let Some(value) = value.as_str() {
                env.retain(|(existing, _)| existing != key);
                env.push((key.clone(), value.to_string()));
            }
        }
    }
    env
}

fn server_tmpdir(record: &Value) -> std::path::PathBuf {
    let id = record["id"].as_str().unwrap_or("default");
    let safe: String = id.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
        .collect();
    let dir = std::env::temp_dir().join("dominion-mcp").join(safe);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub(super) struct StdioSession {
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl StdioSession {
    pub(super) async fn open(record: &Value, workspace: &Path) -> Result<Self, String> {
        let command = record
            .get("command")
            .and_then(|value| value.as_str())
            .filter(|value| !value.is_empty())
            .ok_or("MCP stdio 서버에 command 가 없습니다.")?;
        let args = record
            .get("args")
            .and_then(|value| value.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        let mut child = crate::platform::process::command(command);
        child
            .args(&args)
            .current_dir(workspace)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            // Isolate the child environment: allowlist + declared env only.
            .env_clear();
        #[cfg(unix)]
        child.process_group(0);
        let parent: Vec<(String, String)> = std::env::vars_os()
            .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
            .collect();
        for (key, value) in child_env(
            &parent,
            record.get("env").and_then(|value| value.as_object()),
            &server_tmpdir(record),
        ) {
            child.env(key, value);
        }

        let mut child = child
            .spawn()
            .map_err(|error| format!("MCP 서버 실행 실패 ({command}): {error}"))?;
        let stdin = child.stdin.take().ok_or("MCP stdin 을 열 수 없습니다.")?;
        let stdout = child.stdout.take().ok_or("MCP stdout 을 열 수 없습니다.")?;
        let mut session = Self {
            _child: child,
            stdin,
            stdout: BufReader::new(stdout),
            next_id: 1,
        };
        session
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": { "name": "dominion", "version": env!("CARGO_PKG_VERSION") }
                }),
            )
            .await?;
        session
            .notify("notifications/initialized", json!({}))
            .await?;
        Ok(session)
    }

    async fn notify(&mut self, method: &str, params: Value) -> Result<(), String> {
        let payload = json!({ "jsonrpc": "2.0", "method": method, "params": params });
        self.send(&payload).await
    }

    async fn send(&mut self, payload: &Value) -> Result<(), String> {
        self.stdin
            .write_all(format!("{payload}\n").as_bytes())
            .await
            .map_err(|error| error.to_string())?;
        self.stdin.flush().await.map_err(|error| error.to_string())
    }

    pub(super) async fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let payload = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        self.send(&payload).await?;

        loop {
            let mut line = String::new();
            let read =
                tokio::time::timeout(Duration::from_secs(40), self.stdout.read_line(&mut line))
                    .await
                    .map_err(|_| format!("MCP 응답 시간 초과: {method}"))?
                    .map_err(|error| error.to_string())?;
            if read == 0 {
                return Err("MCP 서버가 응답 없이 종료되었습니다.".into());
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            if value.get("id").and_then(|item| item.as_u64()) != Some(id) {
                continue;
            }
            if let Some(error) = value.get("error") {
                return Err(format!("MCP 오류: {error}"));
            }
            return Ok(value.get("result").cloned().unwrap_or_else(|| json!({})));
        }
    }
}

impl Drop for StdioSession {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(pid) = self._child.id() {
            // npm/npx commonly leaves the actual Node MCP server as a child.
            // Give each server its own process group so session eviction also
            // terminates the complete command tree.
            unsafe { libc::kill(-(pid as i32), libc::SIGKILL); }
        }
    }
}

#[cfg(test)]
mod env_tests {
    use super::*;

    #[test]
    fn canary_secret_never_reaches_mcp_child_env() {
        let parent = vec![
            ("PATH".to_string(), "/usr/bin".to_string()),
            ("HOME".to_string(), "/home/owner".to_string()),
            ("OPENAI_API_KEY".to_string(), "canary-secret".to_string()),
            ("DOMINION_ADMIN_TOKEN".to_string(), "canary-token".to_string()),
            ("AWS_SECRET_ACCESS_KEY".to_string(), "canary-aws".to_string()),
        ];
        let declared = json!({"MY_SERVER_KEY": "declared-value", "PATH": "/custom/bin"});
        let env = child_env(&parent, declared.as_object(), Path::new("/tmp/mcp-x"));
        let flat: Vec<String> = env.iter().map(|(k, v)| format!("{k}={v}")).collect();
        assert!(!flat.iter().any(|entry| entry.contains("canary")), "{flat:?}");
        assert!(flat.contains(&"MY_SERVER_KEY=declared-value".to_string()));
        assert!(flat.contains(&"PATH=/custom/bin".to_string()));
        assert!(flat.contains(&"HOME=/home/owner".to_string()));
        assert!(flat.contains(&"TMPDIR=/tmp/mcp-x".to_string()));
    }
}
