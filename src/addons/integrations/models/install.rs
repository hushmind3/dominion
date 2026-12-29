use crate::state::AppState;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio::process::Command;

// Detection helpers and the runtime snapshot stay in the parent module;
// child modules reach them through `super::`.
use super::{
    lms_bin, llama_installable, llama_server_bin_for, mlx_installable, mlx_runtime_dir,
    mlx_runtime_python, models_dir, runtime_snapshot, walk,
};

pub(crate) async fn install_mlx_runtime(state: &AppState) -> Result<Value, String> {
    let dir = mlx_runtime_dir(state);
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let _ = std::fs::remove_file(dir.join(".ready"));
    let python = std::env::var("DOMINION_PYTHON").unwrap_or_else(|_| "python3".into());
    set_install(json!({
        "status": "checking", "engine": "mlx", "backend": "mlx-lm",
        "tag": "mlx-lm", "downloaded": 0, "total": 0,
        "file": "python -m venv mlx-runtime", "error": "",
    }));
    let venv = tokio::time::timeout(
        Duration::from_secs(180),
        Command::new(&python).args(["-m", "venv"]).arg(&dir).output(),
    )
    .await
    .map_err(|_| "Python 가상환경 생성 시간 초과".to_string())?
    .map_err(|error| format!("Python 실행 실패: {error}"))?;
    if !venv.status.success() {
        return Err(format!(
            "Python 가상환경 생성 실패: {}",
            String::from_utf8_lossy(&venv.stderr).trim()
        ));
    }
    let pip = dir.join(if cfg!(windows) { "Scripts/pip.exe" } else { "bin/pip" });
    set_install(json!({
        "status": "downloading", "engine": "mlx", "backend": "mlx-lm",
        "tag": "mlx-lm", "downloaded": 0, "total": 0,
        "file": "pip install mlx-lm", "error": "",
    }));
    let installed = tokio::time::timeout(
        Duration::from_secs(900),
        Command::new(&pip)
            .args(["install", "--upgrade", "pip"])
            .output(),
    )
    .await
    .map_err(|_| "pip 업그레이드 시간 초과".to_string())?
    .map_err(|error| format!("pip 실행 실패: {error}"))?;
    if !installed.status.success() {
        return Err(format!(
            "pip 업그레이드 실패: {}",
            String::from_utf8_lossy(&installed.stderr).trim()
        ));
    }
    let installed = tokio::time::timeout(
        Duration::from_secs(1800),
        Command::new(&pip).args(["install", "mlx-lm"]).output(),
    )
    .await
    .map_err(|_| "mlx-lm 설치 시간 초과".to_string())?
    .map_err(|error| format!("pip 실행 실패: {error}"))?;
    if !installed.status.success() {
        return Err(format!(
            "mlx-lm 설치 실패: {}",
            String::from_utf8_lossy(&installed.stderr).trim()
        ));
    }
    set_install(json!({
        "status": "verifying", "engine": "mlx", "backend": "mlx-lm",
        "tag": "mlx-lm", "downloaded": 0, "total": 0,
        "file": "import mlx_lm", "error": "",
    }));
    let check = tokio::time::timeout(
        Duration::from_secs(120),
        Command::new(dir.join(if cfg!(windows) { "Scripts/python.exe" } else { "bin/python" }))
            .args(["-c", "import mlx_lm; print(mlx_lm.__version__)"])
            .output(),
    )
    .await
    .map_err(|_| "mlx-lm 검증 시간 초과".to_string())?
    .map_err(|error| format!("mlx-lm 검증 실패: {error}"))?;
    if !check.status.success() {
        return Err(format!(
            "mlx-lm을 불러오지 못했습니다: {}",
            String::from_utf8_lossy(&check.stderr).trim()
        ));
    }
    let version = String::from_utf8_lossy(&check.stdout).trim().to_string();
    std::fs::write(dir.join(".ready"), &version).map_err(|error| error.to_string())?;
    Ok(json!({
        "status": "installed",
        "engine": "mlx",
        "backend": "mlx-lm",
        "path": mlx_runtime_python(state).map(|path| path.to_string_lossy().to_string()),
        "version": version,
        "tag": "mlx-lm",
        "downloaded": 0,
        "total": 0,
        "file": "",
        "error": "",
    }))
}

pub(crate) fn brew_bin() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("DOMINION_BREW_BIN") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
}

fn verify_llama_server(path: &Path) -> Result<String, String> {
    for argument in ["--version", "--help"] {
        let output = std::process::Command::new(path)
            .arg(argument)
            .output()
            .map_err(|error| format!("llama-server 실행 확인 실패: {error}"))?;
        if output.status.success() {
            let version = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
            .trim()
            .chars()
            .take(500)
            .collect::<String>();
            return Ok(version);
        }
    }
    Err("llama-server가 설치되었지만 실행 확인에 실패했습니다.".into())
}

fn llama_release_suffix() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "bin-macos-arm64.zip",
        ("macos", "x86_64") => "bin-macos-x64.zip",
        ("linux", "x86_64") => "bin-ubuntu-x64.zip",
        ("linux", "aarch64") => "bin-ubuntu-arm64.zip",
        ("windows", "x86_64") => "bin-win-cpu-x64.zip",
        ("windows", "aarch64") => "bin-win-cpu-arm64.zip",
        _ => "",
    }
}

static INSTALL_STATE: OnceLock<Mutex<Option<Value>>> = OnceLock::new();

fn install_state() -> &'static Mutex<Option<Value>> {
    INSTALL_STATE.get_or_init(|| Mutex::new(None))
}

pub(crate) fn install_snapshot() -> Value {
    install_state()
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
        .unwrap_or(Value::Null)
}

pub(crate) fn set_install(value: Value) {
    if let Ok(mut guard) = install_state().lock() {
        *guard = Some(value);
    }
}

pub(crate) fn install_active() -> bool {
    install_state()
        .lock()
        .ok()
        .and_then(|guard| {
            guard
                .as_ref()
                .and_then(|value| value["status"].as_str().map(str::to_owned))
        })
        .is_some_and(|status| {
            matches!(
                status.as_str(),
                "checking" | "downloading" | "extracting" | "verifying"
            )
        })
}

pub(crate) fn install_progress(
    status: &str,
    backend: &str,
    tag: &str,
    downloaded: u64,
    total: u64,
    file: &str,
) -> Value {
    json!({
        "status": status,
        "backend": backend,
        "tag": tag,
        "downloaded": downloaded,
        "total": total,
        "file": file,
        "error": "",
        "updatedAt": chrono::Utc::now().to_rfc3339(),
    })
}

/// Windows llama.cpp release assets. CUDA builds need the matching cudart
/// runtime archive extracted beside llama-server.exe; CPU builds are
/// self-contained. `cudart` is optional and only used when the release ships it.
#[derive(Debug, PartialEq, Eq)]
struct WindowsLlamaAssets {
    primary: String,
    cudart: Option<String>,
}

fn choose_windows_assets(names: &[String], has_nvidia: bool, arm64: bool) -> Option<WindowsLlamaAssets> {
    let find = |predicate: &dyn Fn(&str) -> bool| names.iter().find(|name| predicate(name)).cloned();
    if has_nvidia && !arm64 {
        if let Some(primary) = find(&|name| {
            name.starts_with("llama-") && name.contains("-bin-win-cuda-") && name.ends_with("-x64.zip")
        }) {
            let cudart = find(&|name| {
                name.starts_with("cudart-llama-") && name.contains("-bin-win-cuda-") && name.ends_with("-x64.zip")
            });
            return Some(WindowsLlamaAssets { primary, cudart });
        }
    }
    let cpu = if arm64 {
        find(&|name| name.starts_with("llama-") && name.ends_with("-bin-win-cpu-arm64.zip"))
    } else {
        find(&|name| name.starts_with("llama-") && name.ends_with("-bin-win-cpu-x64.zip"))
    }?;
    Some(WindowsLlamaAssets { primary: cpu, cudart: None })
}

#[cfg(target_os = "windows")]
fn detect_nvidia_gpu() -> bool {
    std::process::Command::new("nvidia-smi")
        .args(["--query-gpu=name", "--format=csv,noheader"])
        .output()
        .map(|output| {
            output.status.success() && !String::from_utf8_lossy(&output.stdout).trim().is_empty()
        })
        .unwrap_or(false)
}

#[cfg(not(target_os = "windows"))]
fn detect_nvidia_gpu() -> bool {
    false
}

fn powershell_single_quote(path: &Path) -> String {
    path.to_string_lossy().replace('\'', "''")
}

fn extract_llama_archive(archive: &Path, extracted: &Path) -> Result<(), String> {
    if cfg!(target_os = "macos") {
        let output = std::process::Command::new("ditto")
            .args(["-x", "-k"])
            .arg(archive)
            .arg(extracted)
            .output()
            .map_err(|error| format!("llama.cpp 압축 해제 실행 실패: {error}"))?;
        if output.status.success() {
            return Ok(());
        }
        return Err(format!(
            "llama.cpp 압축 해제 실패: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    if cfg!(target_os = "windows") {
        // Windows 10+ ships bsdtar, which extracts zip archives without extra
        // tooling. Fall back to PowerShell Expand-Archive if tar is missing.
        if let Ok(output) = std::process::Command::new("tar")
            .args(["-xf"])
            .arg(archive)
            .arg("-C")
            .arg(extracted)
            .output()
        {
            if output.status.success() {
                return Ok(());
            }
        }
        let script = format!(
            "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
            powershell_single_quote(archive),
            powershell_single_quote(extracted)
        );
        let output = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()
            .map_err(|error| format!("llama.cpp 압축 해제 실행 실패: {error}"))?;
        if output.status.success() {
            return Ok(());
        }
        return Err(format!(
            "llama.cpp 압축 해제 실패: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let output = std::process::Command::new("unzip")
        .arg("-q")
        .arg(archive)
        .arg("-d")
        .arg(extracted)
        .output()
        .map_err(|error| format!("llama.cpp 압축 해제 실행 실패: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "llama.cpp 압축 해제 실패: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

async fn download_llama_archive(
    client: &reqwest::Client,
    url: &str,
    asset_name: &str,
    destination: &Path,
) -> Result<(), String> {
    let mut response = client
        .get(url)
        .header("User-Agent", "dominion")
        .timeout(Duration::from_secs(900))
        .send()
        .await
        .map_err(|error| format!("llama.cpp 다운로드 실패: {error}"))?
        .error_for_status()
        .map_err(|error| format!("llama.cpp 다운로드 HTTP 오류: {error}"))?;
    let total = response.content_length().unwrap_or(0);
    set_install(install_progress(
        "downloading",
        "release",
        asset_name,
        0,
        total,
        asset_name,
    ));
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("llama.cpp 다운로드 본문 오류: {error}"))?
    {
        bytes.extend_from_slice(&chunk);
        set_install(install_progress(
            "downloading",
            "release",
            asset_name,
            bytes.len() as u64,
            total,
            asset_name,
        ));
    }
    std::fs::write(destination, &bytes).map_err(|error| error.to_string())?;
    Ok(())
}

async fn install_from_release(state: &AppState) -> Result<(PathBuf, String), String> {
    let suffix = llama_release_suffix();
    if suffix.is_empty() {
        return Err("이 플랫폼의 llama.cpp 자동 설치 자산이 없습니다.".into());
    }
    let client = reqwest::Client::new();
    // The newest tag can be an asset-less meta release, so scan the latest
    // few releases for one that actually ships this platform's binary.
    let releases: Vec<Value> = client
        .get("https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=10")
        .header("User-Agent", "dominion")
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|error| format!("llama.cpp 릴리스 조회 실패: {error}"))?
        .error_for_status()
        .map_err(|error| format!("llama.cpp 릴리스 HTTP 오류: {error}"))?
        .json::<Vec<Value>>()
        .await
        .map_err(|error| format!("llama.cpp 릴리스 응답 오류: {error}"))?;
    let windows = cfg!(windows);
    let has_nvidia = detect_nvidia_gpu();
    let arm64 = cfg!(target_arch = "aarch64");
    let mut chosen: Option<(String, String, Option<(String, String)>)> = None;
    for release in &releases {
        let Some(assets) = release["assets"].as_array() else { continue };
        let url_of = |name: &str| {
            assets
                .iter()
                .find(|asset| asset["name"].as_str() == Some(name))
                .and_then(|asset| asset["browser_download_url"].as_str())
                .map(str::to_string)
        };
        if windows {
            let names: Vec<String> = assets
                .iter()
                .filter_map(|asset| asset["name"].as_str().map(str::to_string))
                .collect();
            if let Some(pick) = choose_windows_assets(&names, has_nvidia, arm64) {
                let Some(primary_url) = url_of(&pick.primary) else { continue };
                let cudart = pick
                    .cudart
                    .and_then(|name| url_of(&name).map(|url| (name, url)));
                chosen = Some((pick.primary, primary_url, cudart));
                break;
            }
        } else if let Some(asset) = assets.iter().find(|asset| {
            asset["name"]
                .as_str()
                .is_some_and(|name| name.ends_with(suffix))
        }) {
            let name = asset["name"].as_str().unwrap_or("llama.cpp").to_string();
            let Some(url) = asset["browser_download_url"].as_str() else { continue };
            chosen = Some((name, url.to_string(), None));
            break;
        }
    }
    let Some((asset_name, url, cudart)) = chosen else {
        return Err(format!("llama.cpp 릴리스에 이 플랫폼용 자산이 없습니다 ({suffix})."));
    };
    let temp = state
        .config
        .data_dir
        .join(format!("llama-install-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp).map_err(|error| error.to_string())?;
    let archive = temp.join("llama.zip");
    download_llama_archive(&client, &url, &asset_name, &archive).await?;
    let extracted = temp.join("extracted");
    std::fs::create_dir_all(&extracted).map_err(|error| error.to_string())?;
    set_install(install_progress(
        "extracting",
        "release",
        &asset_name,
        0,
        0,
        &asset_name,
    ));
    extract_llama_archive(&archive, &extracted)?;
    if let Some((cudart_name, cudart_url)) = cudart {
        let cudart_archive = temp.join("cudart.zip");
        download_llama_archive(&client, &cudart_url, &cudart_name, &cudart_archive).await?;
        set_install(install_progress(
            "extracting",
            "release",
            &asset_name,
            0,
            0,
            &cudart_name,
        ));
        extract_llama_archive(&cudart_archive, &extracted)?;
    }
    let mut found = Vec::new();
    walk(&extracted, 0, &mut found);
    let binary = found
        .iter()
        .find(|path| {
            path.file_name().and_then(|name| name.to_str()) == Some("llama-server")
                || path.file_name().and_then(|name| name.to_str()) == Some("llama-server.exe")
        })
        .cloned()
        .ok_or("다운로드한 llama.cpp에 llama-server가 없습니다.")?;
    let source_dir = binary.parent().ok_or("llama-server 경로가 올바르지 않습니다.")?;
    let bin_dir = state.config.data_dir.join("bin");
    std::fs::create_dir_all(&bin_dir).map_err(|error| error.to_string())?;
    let mut files_to_copy: Vec<PathBuf> = std::fs::read_dir(source_dir)
        .map_err(|error| error.to_string())?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    if windows {
        // CUDA/cudart archives keep their DLLs in another directory; flatten
        // every runtime binary beside llama-server.exe so it can find them.
        for path in &found {
            let is_runtime_binary = path.is_file()
                && path
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| {
                        extension.eq_ignore_ascii_case("dll")
                            || extension.eq_ignore_ascii_case("exe")
                    });
            if is_runtime_binary && !files_to_copy.contains(path) {
                files_to_copy.push(path.clone());
            }
        }
    }
    for source in files_to_copy {
        if let Some(file_name) = source.file_name() {
            let target = bin_dir.join(file_name);
            std::fs::copy(&source, &target)
                .map_err(|error| format!("llama.cpp 파일 복사 실패: {error}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(&source)
                    .map(|meta| meta.permissions().mode())
                    .unwrap_or(0o755);
                let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(mode));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&temp);
    let installed = bin_dir.join(if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    });
    Ok((installed, asset_name))
}

async fn run_llama_install(state: &AppState) -> Result<Value, String> {
    let prefer_brew = cfg!(target_os = "macos") && brew_bin().is_some();
    set_install(install_progress(
        "checking",
        if prefer_brew { "homebrew" } else { "release" },
        "",
        0,
        0,
        "",
    ));
    if let Some(brew) = brew_bin().filter(|_| cfg!(target_os = "macos")) {
        set_install(install_progress(
            "downloading",
            "homebrew",
            "llama.cpp",
            0,
            0,
            "brew install llama.cpp",
        ));
        let result = tokio::time::timeout(
            Duration::from_secs(900),
            tokio::process::Command::new(&brew)
                .args(["install", "llama.cpp"])
                .output(),
        )
        .await;
        if let Ok(Ok(output)) = result {
            if output.status.success() {
                set_install(install_progress(
                    "verifying",
                    "homebrew",
                    "llama.cpp",
                    0,
                    0,
                    "",
                ));
                if let Some(path) = llama_server_bin_for(state) {
                    let version = verify_llama_server(&path)?;
                    return Ok(json!({
                        "status": "installed",
                        "method": "homebrew",
                        "backend": "homebrew",
                        "path": path.to_string_lossy(),
                        "version": version,
                        "tag": "llama.cpp",
                        "downloaded": 0,
                        "total": 0,
                        "file": path.to_string_lossy(),
                        "error": "",
                    }));
                }
            }
        }
    }
    let (path, asset) = install_from_release(state).await?;
    set_install(install_progress(
        "verifying",
        "release",
        &asset,
        0,
        0,
        &path.to_string_lossy(),
    ));
    let version = verify_llama_server(&path)?;
    Ok(json!({
        "status": "installed",
        "method": "release",
        "backend": "release",
        "path": path.to_string_lossy(),
        "version": version,
        "tag": asset,
        "downloaded": 0,
        "total": 0,
        "file": path.to_string_lossy(),
        "error": "",
    }))
}

pub(crate) async fn install_llama_server(state: AppState) -> Result<Value, String> {
    if let Some(path) = llama_server_bin_for(&state) {
        let version = verify_llama_server(&path)?;
        set_install(json!({
            "status": "installed",
            "backend": "existing",
            "path": path.to_string_lossy(),
            "version": version,
            "tag": "",
            "downloaded": 0,
            "total": 0,
            "file": path.to_string_lossy(),
            "error": "",
        }));
        return Ok(json!({
            "status": "already_installed",
            "path": path.to_string_lossy(),
            "version": version,
            "setup": install_snapshot(),
            "capabilities": runtime_snapshot(&state)["capabilities"],
        }));
    }
    if !llama_installable(&state) {
        return Err("이 플랫폼에서는 llama.cpp 자동 설치를 지원하지 않습니다.".into());
    }
    if install_active() {
        return Ok(json!({
            "status": "installing",
            "setup": install_snapshot(),
            "capabilities": runtime_snapshot(&state)["capabilities"],
        }));
    }
    set_install(install_progress(
        "checking",
        if cfg!(target_os = "macos") && brew_bin().is_some() {
            "homebrew"
        } else {
            "release"
        },
        "",
        0,
        0,
        "",
    ));
    let task_state = state.clone();
    tokio::spawn(async move {
        let result = match run_llama_install(&task_state).await {
            Ok(result) => result,
            Err(error) => json!({
                "status": "failed",
                "backend": "",
                "tag": "",
                "downloaded": 0,
                "total": 0,
                "file": "",
                "error": error,
                "updatedAt": chrono::Utc::now().to_rfc3339(),
            }),
        };
        set_install(result);
    });
    Ok(json!({
        "status": "installing",
        "setup": install_snapshot(),
        "capabilities": runtime_snapshot(&state)["capabilities"],
    }))
}

/// Installable runtime catalog. The UI renders this list, so adding an engine
/// only needs an entry here plus an install branch where automatic setup is
/// possible. External engines are listed with their official download page.
pub fn runtimes(state: &AppState) -> Value {
    let setup = install_snapshot();
    let installing = setup["status"]
        .as_str()
        .is_some_and(|status| matches!(status, "checking" | "downloading" | "extracting" | "verifying"));
    let setup_engine = setup["engine"].as_str().unwrap_or("llama-cpp");
    let active = |engine: &str| {
        installing
            && (setup_engine == engine
                || (engine == "llama-cpp" && setup["engine"].as_str().is_none()))
    };
    let mlx_version = std::fs::read_to_string(mlx_runtime_dir(state).join(".ready"))
        .unwrap_or_default();
    let bin = |name: &str| {
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|dir| dir.join(name))
            .find(|path| path.is_file())
    };
    let app = |path: &str| {
        let path = PathBuf::from(path);
        path.is_dir().then_some(path)
    };
    let ollama = bin("ollama");
    let vllm = bin("vllm");
    let sglang = bin("sglang");
    let kobold = bin("koboldcpp").or_else(|| app("/Applications/KoboldCpp.app"));
    let jan = app("/Applications/Jan.app");
    let lmstudio = lms_bin();
    let ollama_installable = ollama.is_none()
        && cfg!(target_os = "macos")
        && brew_bin().is_some();
    json!({
        "setup": setup,
        "items": [
            {
                "id": "llama-cpp", "name": "llama.cpp", "formats": ["GGUF"],
                "installed": llama_server_bin_for(state).is_some(),
                "path": llama_server_bin_for(state).map(|path| path.to_string_lossy().to_string()),
                "installable": llama_installable(state), "installing": active("llama-cpp"),
                "installMethod": if cfg!(target_os="macos") && brew_bin().is_some() { "homebrew" } else { "release" },
                "version": "", "url": "https://github.com/ggml-org/llama.cpp",
            },
            {
                "id": "whisper-cpp", "name": "whisper.cpp (음성인식)", "formats": ["GGUF"],
                "installed": voice_bin(&["whisper-cli", "whisper-cpp"]).is_some(),
                "path": voice_bin(&["whisper-cli", "whisper-cpp"]).map(|path| path.to_string_lossy().to_string()),
                "installable": voice_installable(&["whisper-cli", "whisper-cpp"]), "installing": active("whisper-cpp"),
                "installMethod": if brew_bin().is_some() { "homebrew" } else { "external" }, "version": "",
                "url": "https://github.com/ggml-org/whisper.cpp/releases",
            },
            {
                "id": "piper", "name": "Piper (음성합성)", "formats": ["ONNX"],
                "installed": voice_bin(&["piper"]).is_some(),
                "path": voice_bin(&["piper"]).map(|path| path.to_string_lossy().to_string()),
                "installable": piper_installable(), "installing": active("piper"),
                "installMethod": if cfg!(windows) { "pip" } else { "pipx" }, "version": "",
                "url": "https://github.com/rhasspy/piper/releases",
            },
            {
                "id": "mlx-lm", "name": "MLX (mlx-lm)", "formats": ["MLX"],
                "installed": mlx_runtime_python(state).is_some(),
                "path": mlx_runtime_python(state).map(|path| path.to_string_lossy().to_string()),
                "installable": mlx_installable(state), "installing": active("mlx"),
                "installMethod": "python-venv", "version": mlx_version.trim(),
                "url": "https://github.com/ml-explore/mlx-lm",
            },
            {
                "id": "ollama", "name": "Ollama", "formats": ["GGUF"],
                "installed": ollama.is_some(),
                "path": ollama.map(|path| path.to_string_lossy().to_string()),
                "installable": ollama_installable, "installing": active("ollama"),
                "installMethod": "homebrew", "version": "",
                "url": "https://ollama.com/download",
            },
            {
                "id": "lm-studio", "name": "LM Studio", "formats": ["GGUF", "MLX"],
                "installed": lmstudio.is_some(),
                "path": lmstudio.map(|path| path.to_string_lossy().to_string()),
                "installable": false, "installing": false,
                "installMethod": "external", "version": "",
                "url": "https://lmstudio.ai/download",
            },
            {
                "id": "vllm", "name": "vLLM", "formats": ["HF", "GGUF"],
                "installed": vllm.is_some(),
                "path": vllm.map(|path| path.to_string_lossy().to_string()),
                "installable": false, "installing": false,
                "installMethod": "external", "version": "",
                "url": "https://docs.vllm.ai/en/latest/getting_started/installation.html",
            },
            {
                "id": "sglang", "name": "SGLang", "formats": ["HF"],
                "installed": sglang.is_some(),
                "path": sglang.map(|path| path.to_string_lossy().to_string()),
                "installable": false, "installing": false,
                "installMethod": "external", "version": "",
                "url": "https://docs.sglang.ai/get_started/install.html",
            },
            {
                "id": "koboldcpp", "name": "KoboldCpp", "formats": ["GGUF"],
                "installed": kobold.is_some(),
                "path": kobold.map(|path| path.to_string_lossy().to_string()),
                "installable": false, "installing": false,
                "installMethod": "external", "version": "",
                "url": "https://github.com/LostRuins/koboldcpp/releases",
            },
            {
                "id": "jan", "name": "Jan", "formats": ["GGUF"],
                "installed": jan.is_some(),
                "path": jan.map(|path| path.to_string_lossy().to_string()),
                "installable": false, "installing": false,
                "installMethod": "external", "version": "",
                "url": "https://jan.ai/download",
            },
        ],
    })
}

/// Voice engines are looked up on PATH plus the usual Homebrew and user bin
/// folders, because a GUI-launched app does not inherit a shell PATH.
pub(crate) fn runnable_voice_binary(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        return std::fs::metadata(path)
            .map(|meta| meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false);
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub fn voice_bin(names: &[&str]) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect();
    dirs.push(PathBuf::from("/opt/homebrew/bin"));
    dirs.push(PathBuf::from("/usr/local/bin"));
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(PathBuf::from(&home).join(".local/bin"));
        dirs.push(PathBuf::from(&home).join(".cargo/bin"));
    }
    for dir in dirs {
        for name in names {
            for candidate in [name.to_string(), format!("{name}{}", std::env::consts::EXE_SUFFIX)] {
                let path = dir.join(candidate);
                if runnable_voice_binary(&path) {
                    return Some(path);
                }
            }
        }
    }
    None
}

fn voice_installable(names: &[&str]) -> bool {
    voice_bin(names).is_none() && brew_bin().is_some()
}

fn piper_installable() -> bool {
    voice_bin(&["piper"]).is_none() && (brew_bin().is_some() || cfg!(windows))
}

/// One-click install through Homebrew, mirroring the Ollama path: progress is
/// published through the shared setup snapshot the dashboard already polls.
pub(crate) async fn install_brew_voice(
    state: AppState,
    engine: &'static str,
    formula: &'static str,
    probe: &'static [&'static str],
) -> Result<Value, String> {
    if let Some(path) = voice_bin(probe) {
        return Ok(json!({
            "status": "already_installed", "engine": engine,
            "path": path.to_string_lossy(),
            "setup": install_snapshot(),
        }));
    }
    if !voice_installable(probe) {
        return Err("이 플랫폼에서는 Homebrew를 통한 자동 설치만 지원합니다.".into());
    }
    if install_active() {
        return Ok(json!({"status": "installing", "setup": install_snapshot()}));
    }
    set_install(json!({
        "status": "downloading", "engine": engine, "backend": "homebrew",
        "tag": formula, "downloaded": 0, "total": 0,
        "file": format!("brew install {formula}"), "error": "",
    }));
    let brew = brew_bin().ok_or("Homebrew를 찾지 못했습니다.")?;
    let task_state = state.clone();
    tokio::spawn(async move {
        let output = tokio::time::timeout(
            Duration::from_secs(1800),
            Command::new(&brew).args(["install", formula]).output(),
        )
        .await;
        let result = match output {
            Ok(Ok(out)) if out.status.success() => json!({
                "status": "installed", "engine": engine, "backend": "homebrew",
                "tag": formula, "downloaded": 0, "total": 0, "file": "", "error": "",
                "updatedAt": chrono::Utc::now().to_rfc3339(),
            }),
            Ok(Ok(out)) => json!({
                "status": "failed", "engine": engine, "backend": "homebrew",
                "tag": formula, "downloaded": 0, "total": 0, "file": "",
                "error": String::from_utf8_lossy(&out.stderr).trim(),
                "updatedAt": chrono::Utc::now().to_rfc3339(),
            }),
            Ok(Err(error)) => json!({
                "status": "failed", "engine": engine, "backend": "homebrew",
                "tag": formula, "downloaded": 0, "total": 0, "file": "",
                "error": error.to_string(), "updatedAt": chrono::Utc::now().to_rfc3339(),
            }),
            Err(_) => json!({
                "status": "failed", "engine": engine, "backend": "homebrew",
                "tag": formula, "downloaded": 0, "total": 0, "file": "",
                "error": "설치 시간 초과", "updatedAt": chrono::Utc::now().to_rfc3339(),
            }),
        };
        let _ = &task_state;
        set_install(result);
    });
    Ok(json!({"status": "installing", "engine": engine, "setup": install_snapshot()}))
}

/// One-click Piper install: pipx where a shell and Homebrew are available,
/// otherwise the platform Python with `pip --user`.
fn piper_voice_dir(state: &AppState) -> PathBuf {
    models_dir(state).join("piper-voices")
}

fn first_piper_voice(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .extension()
            .map(|value| value.to_string_lossy().eq_ignore_ascii_case("onnx"))
            .unwrap_or(false)
        {
            let mut config = path.as_os_str().to_os_string();
            config.push(".json");
            if Path::new(&config).is_file() {
                return Some(path);
            }
        }
    }
    None
}

/// Downloads a Korean Piper voice (weights + config) from rhasspy/piper-voices
/// so the runtime install finishes with a usable voice instead of a manual step.
async fn download_piper_voice(state: &AppState) -> Result<PathBuf, String> {
    let dir = piper_voice_dir(state);
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    if let Some(existing) = first_piper_voice(&dir) {
        return Ok(existing);
    }
    let client = reqwest::Client::new();
    let tree: Value = client
        .get("https://huggingface.co/api/models/rhasspy/piper-voices/tree/main?recursive=true")
        .header("User-Agent", "dominion")
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(|error| format!("Piper 음성 목록 조회 실패: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Piper 음성 목록 HTTP 오류: {error}"))?
        .json()
        .await
        .map_err(|error| format!("Piper 음성 목록 응답 오류: {error}"))?;
    let paths = tree
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["type"] == "file")
        .filter_map(|item| item["path"].as_str().map(str::to_string))
        .collect::<Vec<_>>();
    let voice = paths
        .iter()
        .find(|path| path.contains("ko_KR") && path.ends_with(".onnx"))
        .or_else(|| paths.iter().find(|path| path.ends_with(".onnx")))
        .ok_or("Piper 음성 파일을 찾지 못했습니다.")?
        .clone();
    let config = format!("{voice}.json");
    for path in [&voice, &config] {
        let url = format!("https://huggingface.co/rhasspy/piper-voices/resolve/main/{path}");
        let bytes = client
            .get(&url)
            .header("User-Agent", "dominion")
            .timeout(Duration::from_secs(900))
            .send()
            .await
            .map_err(|error| format!("Piper 음성 다운로드 실패: {error}"))?
            .error_for_status()
            .map_err(|error| format!("Piper 음성 HTTP 오류: {error}"))?
            .bytes()
            .await
            .map_err(|error| format!("Piper 음성 본문 오류: {error}"))?;
        let name = path.rsplit('/').next().unwrap_or("voice.onnx");
        std::fs::write(dir.join(name), &bytes).map_err(|error| error.to_string())?;
    }
    first_piper_voice(&dir).ok_or_else(|| "Piper 음성을 저장하지 못했습니다.".to_string())
}

pub(crate) async fn install_piper(state: AppState) -> Result<Value, String> {
    if let Some(path) = voice_bin(&["piper"]) {
        return Ok(json!({
            "status": "already_installed", "engine": "piper",
            "path": path.to_string_lossy(),
            "setup": install_snapshot(),
        }));
    }
    if install_active() {
        return Ok(json!({"status": "installing", "setup": install_snapshot()}));
    }
    let (program, args): (String, Vec<String>) = if cfg!(windows) {
        let python = std::env::var("DOMINION_PYTHON")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "python".into());
        (
            python,
            vec!["-m".into(), "pip".into(), "install".into(), "--user".into(), "piper-tts".into()],
        )
    } else {
        (
            "sh".into(),
            vec![
                "-lc".into(),
                "command -v pipx >/dev/null 2>&1 || brew install pipx; pipx install piper-tts".into(),
            ],
        )
    };
    set_install(json!({
        "status": "downloading", "engine": "piper", "backend": "pipx",
        "tag": "piper-tts", "downloaded": 0, "total": 0,
        "file": "pipx install piper-tts", "error": "",
    }));
    let task_state = state.clone();
    tokio::spawn(async move {
        let output = tokio::time::timeout(
            Duration::from_secs(1800),
            Command::new(&program).args(&args).output(),
        )
        .await;
        let installed = voice_bin(&["piper"]);
        let result = match output {
            Ok(Ok(out)) if out.status.success() && installed.is_some() => {
                match download_piper_voice(&task_state).await {
                    Ok(voice) => json!({
                        "status": "installed", "engine": "piper", "backend": "pipx",
                        "tag": "piper-tts", "downloaded": 0, "total": 0,
                        "file": voice.to_string_lossy(), "error": "",
                        "updatedAt": chrono::Utc::now().to_rfc3339(),
                    }),
                    Err(error) => json!({
                        "status": "failed", "engine": "piper", "backend": "pipx",
                        "tag": "piper-tts", "downloaded": 0, "total": 0, "file": "",
                        "error": format!("Piper 실행기는 설치됐지만 음성 파일을 받지 못했습니다: {error}"),
                        "updatedAt": chrono::Utc::now().to_rfc3339(),
                    }),
                }
            }
            Ok(Ok(out)) if out.status.success() => json!({
                "status": "failed", "engine": "piper", "backend": "pipx",
                "tag": "piper-tts", "downloaded": 0, "total": 0, "file": "",
                "error": "설치는 끝났지만 piper 실행 파일을 찾지 못했습니다.",
                "updatedAt": chrono::Utc::now().to_rfc3339(),
            }),
            Ok(Ok(out)) => json!({
                "status": "failed", "engine": "piper", "backend": "pipx",
                "tag": "piper-tts", "downloaded": 0, "total": 0, "file": "",
                "error": String::from_utf8_lossy(&out.stderr).trim(),
                "updatedAt": chrono::Utc::now().to_rfc3339(),
            }),
            Ok(Err(error)) => json!({
                "status": "failed", "engine": "piper", "backend": "pipx",
                "tag": "piper-tts", "downloaded": 0, "total": 0, "file": "",
                "error": error.to_string(), "updatedAt": chrono::Utc::now().to_rfc3339(),
            }),
            Err(_) => json!({
                "status": "failed", "engine": "piper", "backend": "pipx",
                "tag": "piper-tts", "downloaded": 0, "total": 0, "file": "",
                "error": "설치 시간 초과", "updatedAt": chrono::Utc::now().to_rfc3339(),
            }),
        };
        let _ = &task_state;
        set_install(result);
    });
    Ok(json!({"status": "installing", "engine": "piper", "setup": install_snapshot()}))
}


#[cfg(test)]
mod windows_install_tests {
    use super::*;

    fn release_assets() -> Vec<String> {
        [
            "cudart-llama-bin-win-cuda-12.4-x64.zip",
            "cudart-llama-bin-win-cuda-13.5-x64.zip",
            "llama-b13805-bin-win-cpu-x64.zip",
            "llama-b13805-bin-win-cpu-arm64.zip",
            "llama-b13805-bin-win-cuda-12.4-x64.zip",
            "llama-b13805-bin-win-cuda-13.5-x64.zip",
            "llama-b13805-bin-win-vulkan-x64.zip",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    }

    #[test]
    fn windows_x64_prefers_cuda_with_matching_cudart_when_nvidia_is_present() {
        let choice = choose_windows_assets(&release_assets(), true, false).unwrap();
        assert_eq!(choice.primary, "llama-b13805-bin-win-cuda-12.4-x64.zip");
        assert_eq!(
            choice.cudart.as_deref(),
            Some("cudart-llama-bin-win-cuda-12.4-x64.zip")
        );
        assert!(llama_release_suffix().contains("win") || !cfg!(windows));
    }

    #[test]
    fn windows_x64_falls_back_to_cpu_without_gpu_or_cuda_asset() {
        let cpu = choose_windows_assets(&release_assets(), false, false).unwrap();
        assert_eq!(cpu.primary, "llama-b13805-bin-win-cpu-x64.zip");
        assert_eq!(cpu.cudart, None);
        let no_cuda: Vec<String> = vec!["llama-b1-bin-win-cpu-x64.zip".into()];
        let fallback = choose_windows_assets(&no_cuda, true, false).unwrap();
        assert_eq!(fallback.primary, "llama-b1-bin-win-cpu-x64.zip");
        assert_eq!(fallback.cudart, None);
    }

    #[test]
    fn windows_arm64_uses_arm64_cpu_asset() {
        let choice = choose_windows_assets(&release_assets(), true, true).unwrap();
        assert_eq!(choice.primary, "llama-b13805-bin-win-cpu-arm64.zip");
        assert_eq!(choice.cudart, None);
    }
}
