use crate::state::AppState;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use sha2::{Digest, Sha256};
use tokio::process::Command;

/// Pinned mlx-lm release (PyPI latest verified 2026-12-14). Installing
/// whatever is newest on the day is a supply-chain coin flip; bump this
/// deliberately, or override per-install with DOMINION_MLX_LM_VERSION.
pub(crate) const MLX_LM_PINNED_VERSION: &str = "0.32.2";

fn mlx_lm_requirement() -> String {
    let version = std::env::var("DOMINION_MLX_LM_VERSION")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| MLX_LM_PINNED_VERSION.to_string());
    format!("mlx-lm=={}", version.trim())
}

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
        "file": mlx_lm_requirement(), "error": "",
    }));
    let installed = tokio::time::timeout(
        Duration::from_secs(1800),
        Command::new(&pip).args(["install", &mlx_lm_requirement()]).output(),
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
    let pinned = mlx_lm_requirement();
    let expected = pinned.trim_start_matches("mlx-lm==");
    if version != expected {
        return Err(format!(
            "mlx-lm 버전이 고정값과 다릅니다: 설치됨 {version}, 고정 {expected}"
        ));
    }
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

async fn install_from_release(state: &AppState) -> Result<(PathBuf, String), String> {
    let suffix = llama_release_suffix();
    if suffix.is_empty() {
        return Err("이 플랫폼의 llama.cpp 자동 설치 자산이 없습니다.".into());
    }
    let client = reqwest::Client::new();
    // DOMINION_LLAMA_CPP_TAG pins a release (e.g. "b7000"); default tracks
    // latest but only with digest verification below — never unverified.
    let release_url = match std::env::var("DOMINION_LLAMA_CPP_TAG") {
        Ok(tag) if !tag.trim().is_empty() => format!(
            "https://api.github.com/repos/ggml-org/llama.cpp/releases/tags/{}",
            tag.trim()
        ),
        _ => "https://api.github.com/repos/ggml-org/llama.cpp/releases/latest".to_string(),
    };
    let release = client
        .get(&release_url)
        .header("User-Agent", "dominion")
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|error| format!("llama.cpp 릴리스 조회 실패: {error}"))?
        .error_for_status()
        .map_err(|error| format!("llama.cpp 릴리스 HTTP 오류: {error}"))?
        .json::<Value>()
        .await
        .map_err(|error| format!("llama.cpp 릴리스 응답 오류: {error}"))?;
    let asset = release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|asset| {
            asset["name"]
                .as_str()
                .is_some_and(|name| name.ends_with(suffix))
        })
        .ok_or_else(|| format!("llama.cpp 릴리스에 {suffix} 자산이 없습니다."))?;
    let asset_name = asset["name"]
        .as_str()
        .unwrap_or("llama.cpp")
        .to_string();
    let url = asset["browser_download_url"]
        .as_str()
        .ok_or("llama.cpp 다운로드 주소가 없습니다.")?;
    // GitHub publishes a sha256 digest per release asset. Fail closed when
    // it is absent: an unverified executable download is code execution
    // trusting whoever controls the release that day.
    let expected_digest = asset_digest(asset)
        .ok_or("llama.cpp 릴리스 자산에 SHA-256 다이제스트가 없어 설치를 거부했습니다.")?;
    let temp = state
        .config
        .data_dir
        .join(format!("llama-install-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp).map_err(|error| error.to_string())?;
    let archive = temp.join("llama.zip");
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
        &asset_name,
        0,
        total,
        &asset_name,
    ));
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("llama.cpp 다운로드 본문 오류: {error}"))?
    {
        if bytes.len() + chunk.len() > MAX_LLAMA_ARCHIVE_BYTES {
            return Err("llama.cpp 다운로드가 허용 크기를 초과했습니다.".into());
        }
        bytes.extend_from_slice(&chunk);
        set_install(install_progress(
            "downloading",
            "release",
            &asset_name,
            bytes.len() as u64,
            total,
            &asset_name,
        ));
    }
    verify_sha256(&bytes, &expected_digest)
        .map_err(|error| format!("llama.cpp 체크섬 검증 실패: {error}"))?;
    std::fs::write(&archive, &bytes).map_err(|error| error.to_string())?;
    set_install(install_progress(
        "extracting",
        "release",
        &asset_name,
        bytes.len() as u64,
        total,
        &asset_name,
    ));
    let extracted = temp.join("extracted");
    std::fs::create_dir_all(&extracted).map_err(|error| error.to_string())?;
    let output = if cfg!(target_os = "macos") {
        std::process::Command::new("ditto")
            .args(["-x", "-k"])
            .arg(&archive)
            .arg(&extracted)
            .output()
    } else {
        std::process::Command::new("unzip")
            .arg("-q")
            .arg(&archive)
            .arg("-d")
            .arg(&extracted)
            .output()
    }
    .map_err(|error| format!("llama.cpp 압축 해제 실행 실패: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "llama.cpp 압축 해제 실패: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let mut found = Vec::new();
    walk(&extracted, 0, &mut found);
    let binary = found
        .into_iter()
        .find(|path| {
            path.file_name().and_then(|name| name.to_str()) == Some("llama-server")
                || path.file_name().and_then(|name| name.to_str()) == Some("llama-server.exe")
        })
        .ok_or("다운로드한 llama.cpp에 llama-server가 없습니다.")?;
    let source_dir = binary.parent().ok_or("llama-server 경로가 올바르지 않습니다.")?;
    let bin_dir = state.config.data_dir.join("bin");
    std::fs::create_dir_all(&bin_dir).map_err(|error| error.to_string())?;
    for entry in std::fs::read_dir(source_dir).map_err(|error| error.to_string())?.flatten() {
        let source = entry.path();
        if source.is_file() {
            let target = bin_dir.join(entry.file_name());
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


/// Hard cap for a llama.cpp release archive held in memory.
const MAX_LLAMA_ARCHIVE_BYTES: usize = 512 * 1024 * 1024;

/// Extract the `sha256:<hex>` digest GitHub attaches to a release asset.
fn asset_digest(asset: &Value) -> Option<String> {
    let digest = asset["digest"].as_str()?;
    let hex = digest.strip_prefix("sha256:")?;
    (hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| hex.to_ascii_lowercase())
}

/// Constant-shape checksum check shared by the install path and its tests.
fn verify_sha256(bytes: &[u8], expected_hex: &str) -> Result<(), String> {
    let actual = format!("{:x}", Sha256::digest(bytes));
    if actual == expected_hex.to_ascii_lowercase() {
        Ok(())
    } else {
        Err(format!("기대 {expected_hex}, 실제 {actual}"))
    }
}

#[cfg(test)]
mod checksum_tests {
    use super::*;

    #[test]
    fn sha256_verification_accepts_match_and_rejects_tampering() {
        // Known vector: sha256("abc").
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verify_sha256(b"abc", expected).is_ok());
        assert!(verify_sha256(b"abd", expected).is_err());
        assert!(verify_sha256(b"", expected).is_err());
    }

    #[test]
    fn asset_digest_requires_well_formed_sha256() {
        let good = json!({"digest": format!("sha256:{}", "a".repeat(64))});
        assert_eq!(asset_digest(&good).unwrap(), "a".repeat(64));
        for bad in [
            json!({}),
            json!({"digest": "md5:abc"}),
            json!({"digest": "sha256:xyz"}),
            json!({"digest": format!("sha256:{}", "a".repeat(63))}),
        ] {
            assert!(asset_digest(&bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn mlx_lm_requirement_is_pinned() {
        assert_eq!(mlx_lm_requirement(), format!("mlx-lm=={MLX_LM_PINNED_VERSION}"));
    }
}
