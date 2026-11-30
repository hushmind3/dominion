//! H10 remote offsite backup transfer (HTTP PUT target, S3-compatible).
//!
//! Uploads retry, verify the remote copy by SHA-256 (echo header or GET), and
//! never delete the local snapshot on remote failure. Outcomes are audited.
use crate::state::AppState;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct RemoteConfig {
    pub base_url: String,
    pub token: String,
    pub retries: u32,
    pub timeout_secs: u64,
}

#[derive(Clone, Debug)]
pub struct RemoteReport {
    pub uploaded: bool,
    pub verified: bool,
    pub url: String,
    pub sha256: String,
    pub attempts: u32,
    pub error: String,
}

fn env_string(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub fn from_env() -> Option<RemoteConfig> {
    let base_url = env_string("DOMINION_BACKUP_REMOTE_URL")?;
    Some(RemoteConfig {
        base_url,
        token: env_string("DOMINION_BACKUP_REMOTE_TOKEN").unwrap_or_default(),
        retries: env_string("DOMINION_BACKUP_REMOTE_RETRIES")
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(2)
            .min(5),
        timeout_secs: env_string("DOMINION_BACKUP_REMOTE_TIMEOUT_SECS")
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(30)
            .clamp(1, 300),
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

async fn file_sha256(path:&Path)->Result<(String,u64),String>{
    use tokio::io::AsyncReadExt;
    let mut file=tokio::fs::File::open(path).await.map_err(|error|error.to_string())?;
    let mut hasher=Sha256::new();
    let mut buffer=[0u8;64*1024];
    let mut length=0u64;
    loop{
        let count=file.read(&mut buffer).await.map_err(|error|error.to_string())?;
        if count==0{break;}
        hasher.update(&buffer[..count]);
        length=length.saturating_add(count as u64);
    }
    Ok((format!("{:x}",hasher.finalize()),length))
}

async fn verify_get(
    client: &reqwest::Client,
    url: &str,
    token: &str,
    expected: &str,
    expected_len: u64,
) -> bool {
    let mut request = client.get(url);
    if !token.is_empty() {
        request = request.bearer_auth(token);
    }
    let Ok(mut response) = request.send().await else {
        return false;
    };
    if !response.status().is_success() {
        return false;
    }
    if response.content_length().is_some_and(|length|length!=expected_len){
        return false;
    }
    let mut hasher=Sha256::new();
    let mut length=0u64;
    while let Some(chunk)=match response.chunk().await{Ok(chunk)=>chunk,Err(_)=>return false}{
        length=length.saturating_add(chunk.len() as u64);
        if length>expected_len{return false;}
        hasher.update(&chunk);
    }
    length==expected_len && format!("{:x}",hasher.finalize())==expected
}

// Preserve the configured path/query for the request, but never expose
// credentials or signed query parameters in API reports or audit logs.
fn remote_target(base: &str, name: &str) -> Result<(reqwest::Url, String), String> {
    let mut target = reqwest::Url::parse(base)
        .map_err(|_| "invalid remote backup URL".to_string())?;
    if !matches!(target.scheme(), "http" | "https") || target.host_str().is_none()
        || !target.username().is_empty() || target.password().is_some() {
        return Err("remote backup URL must be HTTP(S) without embedded credentials".into());
    }
    target.set_fragment(None);
    target.path_segments_mut()
        .map_err(|_| "remote backup URL cannot contain a file path".to_string())?
        .pop_if_empty().push(name);
    let mut public = target.clone();
    public.set_query(None);
    Ok((target, public.to_string()))
}

pub async fn upload(path: &Path, config: &RemoteConfig) -> RemoteReport {
    let (checksum,expected_len) = match file_sha256(path).await {
        Ok(result) => result,
        Err(error) => {
            return RemoteReport {
                uploaded: false,
                verified: false,
                url: String::new(),
                sha256: String::new(),
                attempts: 0,
                error: error.to_string(),
            }
        }
    };
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("backup.enc");
    let (target, url) = match remote_target(&config.base_url, name) {
        Ok(result) => result,
        Err(error) => return RemoteReport {
            uploaded: false, verified: false, url: String::new(),
            sha256: checksum, attempts: 0, error,
        },
    };
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(config.timeout_secs))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            return RemoteReport {
                uploaded: false,
                verified: false,
                url,
                sha256: checksum,
                attempts: 0,
                error: error.to_string(),
            }
        }
    };
    let total_attempts = config.retries.saturating_add(1);
    let mut last_error = String::new();
    let mut attempts = 0;
    let mut uploaded = false;
    for attempt in 1..=total_attempts {
        let file=match tokio::fs::File::open(path).await{
            Ok(file)=>file,
            Err(error)=>{
                last_error=error.to_string();
                break;
            }
        };
        let body_stream=futures_util::stream::try_unfold(file,|mut file|async move{
            use tokio::io::AsyncReadExt;
            let mut chunk=vec![0u8;64*1024];
            let count=file.read(&mut chunk).await?;
            if count==0{return Ok::<_,std::io::Error>(None);}
            chunk.truncate(count);
            Ok(Some((chunk,file)))
        });
        attempts = attempt;
        let mut request = client
            .put(target.clone())
            .header("Content-Type", "application/octet-stream")
            .header("x-dominion-sha256", &checksum)
            .header(reqwest::header::CONTENT_LENGTH,expected_len)
            .body(reqwest::Body::wrap_stream(body_stream));
        if !config.token.is_empty() {
            request = request.bearer_auth(&config.token);
        }
        match request.send().await {
            Ok(response) if response.status().is_success() => {
                uploaded = true;
                let echoed = response
                    .headers()
                    .get("x-dominion-sha256")
                    .and_then(|value| value.to_str().ok())
                    == Some(checksum.as_str());
                if echoed || verify_get(&client, target.as_str(), &config.token, &checksum, expected_len).await {
                    return RemoteReport {
                        uploaded: true,
                        verified: true,
                        url,
                        sha256: checksum,
                        attempts: attempt,
                        error: String::new(),
                    };
                }
                last_error = "remote checksum verification failed".to_string();
            }
            Ok(response) => {
                last_error = format!("remote PUT failed: HTTP {}", response.status());
            }
            Err(error) => {
                last_error = error.without_url().to_string();
            }
        }
        if attempt < total_attempts {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
    RemoteReport {
        uploaded,
        verified: false,
        url,
        sha256: checksum,
        attempts,
        error: last_error,
    }
}

pub async fn upload_if_configured(
    state: &AppState,
    path: &Path,
) -> Option<RemoteReport> {
    let config = from_env()?;
    let report = upload(path, &config).await;
    if report.uploaded && report.verified {
        state.store.audit(
            "backup.remote_uploaded",
            json!({
                "path": path.to_string_lossy(),
                "url": report.url,
                "sha256": report.sha256,
                "attempts": report.attempts,
            }),
        );
    } else {
        state.store.audit(
            "backup.remote_failed",
            json!({
                "path": path.to_string_lossy(),
                "url": report.url,
                "attempts": report.attempts,
                "error": report.error,
            }),
        );
    }
    Some(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    fn sink(failures_first: usize, echo: bool) -> (u16, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hashes = Arc::new(Mutex::new(Vec::new()));
        let observed = hashes.clone();
        std::thread::spawn(move || {
            let mut seen = 0usize;
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                seen += 1;
                let mut bytes = Vec::new();
                let mut chunk = [0u8; 4096];
                let end = loop {
                    let read = stream.read(&mut chunk).unwrap_or(0);
                    if read == 0 {
                        return;
                    }
                    bytes.extend_from_slice(&chunk[..read]);
                    if let Some(at) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                        break at + 4;
                    }
                };
                let headers = String::from_utf8_lossy(&bytes[..end]).to_string();
                let length = headers
                    .lines()
                    .find_map(|line| {
                        line.to_lowercase()
                            .strip_prefix("content-length:")
                            .and_then(|value| value.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                while bytes.len() < end + length {
                    let read = stream.read(&mut chunk).unwrap_or(0);
                    if read == 0 {
                        return;
                    }
                    bytes.extend_from_slice(&chunk[..read]);
                }
                if seen <= failures_first {
                    let _ = stream.write_all(
                        b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    continue;
                }
                let body = &bytes[end..end + length];
                let hash = sha256_hex(body);
                observed.lock().unwrap().push(hash.clone());
                let header = if echo { &hash } else { "wrong" };
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nx-dominion-sha256: {header}\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        (port, hashes)
    }

    fn backup_file() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("dominion-remote-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("dominion-test.sqlite.enc");
        std::fs::write(&path, b"encrypted-backup-bytes").unwrap();
        path
    }

    #[tokio::test]
    async fn authenticated_get_verifies_upload_without_checksum_echo() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let original = b"encrypted-backup-bytes".to_vec();
        let expected = original.clone();
        let server = std::thread::spawn(move || {
            for (index, incoming) in listener.incoming().take(2).enumerate() {
                let mut stream = incoming.unwrap();
                stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
                let mut bytes = Vec::new();
                let mut chunk = [0u8; 4096];
                let end = loop {
                    let read = stream.read(&mut chunk).unwrap();
                    assert!(read > 0, "request closed before headers");
                    bytes.extend_from_slice(&chunk[..read]);
                    if let Some(at) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                        break at + 4;
                    }
                };
                let headers = String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase();
                assert!(headers.contains("authorization: bearer private-token"));
                if index == 0 {
                    assert!(headers.starts_with("put "));
                    let length = headers.lines().find_map(|line| {
                        line.strip_prefix("content-length:")
                            .and_then(|value| value.trim().parse::<usize>().ok())
                    }).unwrap();
                    while bytes.len() < end + length {
                        let read = stream.read(&mut chunk).unwrap();
                        assert!(read > 0);
                        bytes.extend_from_slice(&chunk[..read]);
                    }
                    assert_eq!(&bytes[end..end + length], expected.as_slice());
                    stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                } else {
                    assert!(headers.starts_with("get "));
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        expected.len()
                    );
                    stream.write_all(response.as_bytes()).unwrap();
                    stream.write_all(&expected).unwrap();
                }
            }
        });
        let path = backup_file();
        let config = RemoteConfig {
            base_url: format!("http://127.0.0.1:{port}/backups"),
            token: "private-token".into(),
            retries: 0,
            timeout_secs: 5,
        };
        let report = upload(&path, &config).await;
        assert!(report.uploaded && report.verified, "{report:?}");
        server.join().unwrap();
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn remote_url_preserves_request_query_without_exposing_it() {
        let (target, public) = remote_target(
            "https://example.com/backups/?signature=secret#ignored", "a b#c.enc"
        ).unwrap();
        assert_eq!(target.path(), "/backups/a%20b%23c.enc");
        assert_eq!(target.query(), Some("signature=secret"));
        assert_eq!(public, "https://example.com/backups/a%20b%23c.enc");
        assert!(remote_target("https://user:secret@example.com", "a.enc").is_err());
        assert!(remote_target("file:///tmp", "a.enc").is_err());
    }

    #[tokio::test]
    async fn upload_verifies_the_remote_checksum() {
        let (port, hashes) = sink(0, true);
        let path = backup_file();
        let config = RemoteConfig {
            base_url: format!("http://127.0.0.1:{port}/backups"),
            token: "secret".into(),
            retries: 0,
            timeout_secs: 5,
        };
        let report = upload(&path, &config).await;
        assert!(report.uploaded && report.verified, "{report:?}");
        assert_eq!(report.attempts, 1);
        assert_eq!(hashes.lock().unwrap().as_slice(), &[report.sha256.clone()]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[tokio::test]
    async fn upload_retries_then_succeeds() {
        let (port, _) = sink(1, true);
        let path = backup_file();
        let config = RemoteConfig {
            base_url: format!("http://127.0.0.1:{port}/backups"),
            token: String::new(),
            retries: 1,
            timeout_secs: 5,
        };
        let report = upload(&path, &config).await;
        assert!(report.uploaded, "{report:?}");
        assert_eq!(report.attempts, 2);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[tokio::test]
    async fn a_checksum_mismatch_is_a_failure_and_keeps_the_local_file() {
        let (port, _) = sink(0, false);
        let path = backup_file();
        let config = RemoteConfig {
            base_url: format!("http://127.0.0.1:{port}/backups"),
            token: String::new(),
            retries: 0,
            timeout_secs: 2,
        };
        let report = upload(&path, &config).await;
        assert!(report.uploaded && !report.verified, "{report:?}");
        assert!(report.error.contains("checksum"), "{report:?}");
        assert!(path.is_file(), "local snapshot must be retained");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
