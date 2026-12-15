use crate::{addons::models, state::AppState};
use axum::{
    body::Bytes,
    extract::{Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::io::AsyncWriteExt;

const MAX_AUDIO_BYTES: usize = 25 * 1024 * 1024;

/// Remove temporary recordings if the HTTP future is cancelled.
struct TempAudioDirectory(PathBuf);
impl Drop for TempAudioDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn find_file(dir: &Path, depth: usize, matches: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    if depth > 4 || !dir.is_dir() {
        return None;
    }
    let mut dirs = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            dirs.push(path);
        } else if matches(&path) {
            return Some(path);
        }
    }
    dirs.into_iter().find_map(|dir| find_file(&dir, depth + 1, matches))
}

/// Whisper weights are plain ggml/gguf files; prefer a file that names the
/// engine so a chat model in the same folder is never picked by accident.
fn english_only_whisper_name(name: &str) -> bool {
    name.ends_with(".en.bin") || name.ends_with(".en.gguf")
        || name.contains(".en-") || name.contains(".en_")
}

fn whisper_weight_name(name: &str, language: &str) -> bool {
    let extension = name.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("");
    if !matches!(extension, "bin" | "gguf") {
        return false;
    }
    // whisper.cpp weights use ggml-base.bin / ggml-large-v3.bin.
    // Other GGML chat models in the same folder must never be selected.
    let known_family = name.strip_prefix("ggml-").is_some_and(|suffix| {
        ["tiny", "base", "small", "medium", "large", "distil", "turbo"]
            .iter().any(|family| suffix.strip_prefix(*family).is_some_and(
                |tail| tail.starts_with('.') || tail.starts_with('-') || tail.starts_with('_')
            ))
    });
    (name.contains("whisper") || known_family)
        && (language != "ko" || !english_only_whisper_name(name))
}

fn whisper_model(state: &AppState, language: &str) -> Option<PathBuf> {
    let root = models::models_dir(state);
    let is_whisper = |path: &Path| -> bool {
        path.file_name().is_some_and(|name| {
            whisper_weight_name(&name.to_string_lossy().to_ascii_lowercase(), language)
        })
    };
    find_file(&root, 0, &is_whisper)
}

fn valid_piper_model(path: &Path) -> bool {
    if !path.extension().is_some_and(|ext| ext.to_string_lossy().eq_ignore_ascii_case("onnx")) {
        return false;
    }
    let mut config = path.as_os_str().to_os_string();
    config.push(".json");
    let Ok(bytes) = std::fs::read(Path::new(&config)) else { return false };
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else { return false };
    // Ordinary ONNX chat/classifier models may also have a .json sidecar.
    value["audio"]["sample_rate"].as_u64().is_some_and(|rate| rate > 0)
        && (value["phoneme_type"].as_str().is_some()
            || value["phoneme_id_map"].as_object().is_some())
}

/// Piper models carry a language code in the sidecar. Using an arbitrary
/// installed voice for another language produces garbled speech, especially
/// when an English voice is mistakenly used for Korean text.
fn piper_voice_language(path: &Path) -> Option<&'static str> {
    let mut sidecar=path.as_os_str().to_os_string();
    sidecar.push(".json");
    let info=std::fs::read(Path::new(&sidecar)).ok()
        .and_then(|bytes|serde_json::from_slice::<Value>(&bytes).ok());
    let declared=info.as_ref().and_then(|value|
        value["language"]["code"].as_str()
            .or_else(||value["espeak"]["voice"].as_str())
    );
    let fallback=path.file_stem().and_then(|name|name.to_str());
    let code=declared.or(fallback)?.to_ascii_lowercase();
    if code=="ko" || code.starts_with("ko_") || code.starts_with("ko-") {
        Some("ko")
    } else if code=="en" || code.starts_with("en_") || code.starts_with("en-") {
        Some("en")
    } else {
        None
    }
}

fn piper_voice(state: &AppState, language: Option<&str>) -> Option<PathBuf> {
    let root = models::models_dir(state);
    find_file(&root, 0, &|path| {
        valid_piper_model(path) &&
            language.is_none_or(|lang|piper_voice_language(path)==Some(lang))
    })
}

fn engine_status() -> Value {
    json!({
        "whisperBin": models::voice_bin(&["whisper-cli", "whisper-cpp"])
            .map(|path| path.to_string_lossy().to_string()),
        "piperBin": models::voice_bin(&["piper"]).map(|path| path.to_string_lossy().to_string()),
    })
}

pub async fn status(State(state): State<AppState>) -> Json<Value> {
    let engines = engine_status();
    let whisper_ko = whisper_model(&state, "ko");
    let whisper_en = whisper_model(&state, "en");
    let languages: Vec<&str> = [("ko", whisper_ko.is_some()), ("en", whisper_en.is_some())]
        .into_iter().filter_map(|(lang, found)| found.then_some(lang)).collect();
    let piper = piper_voice(&state,None);
    let piper_languages:Vec<&str>=["ko","en"].into_iter().filter(|language|
        piper_voice(&state,Some(language)).is_some()
    ).collect();
    Json(json!({
        "whisper": {
            "available": engines["whisperBin"].is_string() && !languages.is_empty(),
            "engine": engines["whisperBin"],
            "model": whisper_ko.or(whisper_en).map(|path| path.to_string_lossy().to_string()),
            "languages": languages,
        },
        "piper": {
            "available": engines["piperBin"].is_string() && piper.is_some(),
            "engine": engines["piperBin"],
            "model": piper.map(|path| path.to_string_lossy().to_string()),
            "languages": piper_languages,
        },
    }))
}

#[derive(serde::Deserialize)]
pub struct VoiceQuery {
    lang: Option<String>,
}

fn transcription_language(language: Option<&str>) -> Option<&'static str> {
    match language {
        None | Some("ko") => Some("ko"),
        Some("en") => Some("en"),
        _ => None,
    }
}

pub async fn transcribe(State(state): State<AppState>, Query(query): Query<VoiceQuery>, body: Bytes) -> Response {
    let started = std::time::Instant::now();
    let Some(language) = transcription_language(query.lang.as_deref()) else {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "Unsupported voice language"}))).into_response();
    };
    if body.len() < 128 {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "오디오가 비어 있습니다."}))).into_response();
    }
    if body.len() > MAX_AUDIO_BYTES {
        return (StatusCode::PAYLOAD_TOO_LARGE, Json(json!({"error": "오디오가 너무 큽니다."}))).into_response();
    }
    let Some(engine) = models::voice_bin(&["whisper-cli", "whisper-cpp"]) else {
        return (StatusCode::CONFLICT, Json(json!({"error": "whisper 실행기가 설치되어 있지 않습니다."}))).into_response();
    };
    let Some(model) = whisper_model(&state, language) else {
        return (StatusCode::CONFLICT, Json(json!({"error": "whisper 모델이 설치되어 있지 않습니다."}))).into_response();
    };
    let work = std::env::temp_dir().join(format!("dominion-voice-{}", uuid::Uuid::new_v4()));
    if std::fs::create_dir_all(&work).is_err() {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": "임시 폴더를 만들지 못했습니다."}))).into_response();
    }
    let _temp_cleanup = TempAudioDirectory(work.clone());
    let audio = work.join("input.wav");
    let out = work.join("out");
    let write = async {
        let mut file = tokio::fs::File::create(&audio).await?;
        file.write_all(&body).await?;
        file.flush().await
    };
    if let Err(error) = write.await {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": error.to_string()}))).into_response();
    }
    let run = tokio::time::timeout(
        Duration::from_secs(300),
        tokio::process::Command::new(&engine)
            .arg("-m").arg(&model)
            .arg("-f").arg(&audio)
            .arg("-l").arg(language)
            .arg("-otxt")
            .arg("-of").arg(&out)
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .output(),
    )
    .await;
    let text = match run {
        Ok(Ok(output)) if output.status.success() => {
            let file = out.with_extension("txt");
            std::fs::read_to_string(&file).unwrap_or_default().trim().to_string()
        }
        Ok(Ok(output)) => {
            let error = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return (StatusCode::BAD_GATEWAY, Json(json!({"error": error}))).into_response();
        }
        Ok(Err(error)) => {
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": error.to_string()}))).into_response();
        }
        Err(_) => {
            return (StatusCode::GATEWAY_TIMEOUT, Json(json!({"error": "음성인식 시간 초과"}))).into_response();
        }
    };
    let elapsed_ms = started.elapsed().as_millis() as u64;
    state.store.audit("voice.transcribe", json!({"elapsedMs": elapsed_ms, "audioBytes": body.len()}));
    Json(json!({"text": text, "elapsedMs": elapsed_ms})).into_response()
}

pub async fn speak(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let started = std::time::Instant::now();
    let text = body.get("text").and_then(|value| value.as_str()).unwrap_or("").trim();
    if text.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "읽을 문장이 없습니다."}))).into_response();
    }
    if text.chars().count() > 2000 {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "문장이 너무 깁니다."}))).into_response();
    }
    let Some(engine) = models::voice_bin(&["piper"]) else {
        return (StatusCode::CONFLICT, Json(json!({"error": "piper 실행기가 설치되어 있지 않습니다."}))).into_response();
    };
    let language=match body.get("language").and_then(Value::as_str) {
        Some("ko")=>Some("ko"),
        Some("en")=>Some("en"),
        None=>None,
        _=>return (StatusCode::BAD_REQUEST,Json(json!({"error":"지원하지 않는 음성 언어입니다."}))).into_response(),
    };
    let Some(model) = piper_voice(&state,language) else {
        return (StatusCode::CONFLICT, Json(json!({"error": "해당 언어의 Piper 음성 모델이 설치되어 있지 않습니다."}))).into_response();
    };
    let work = std::env::temp_dir().join(format!("dominion-tts-{}", uuid::Uuid::new_v4()));
    if std::fs::create_dir_all(&work).is_err() {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": "임시 폴더를 만들지 못했습니다."}))).into_response();
    }
    let _temp_cleanup = TempAudioDirectory(work.clone());
    let out = work.join("speech.wav");
    let mut child = match tokio::process::Command::new(&engine)
        .arg("-m").arg(&model)
        .arg("-f").arg(&out)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": error.to_string()}))).into_response();
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{text}\n").as_bytes()).await;
        let _ = stdin.shutdown().await;
    }
    let result = tokio::time::timeout(Duration::from_secs(120), child.wait_with_output()).await;
    match result {
        Ok(Ok(output)) if output.status.success() => {}
        Ok(Ok(output)) => {
            let error = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return (StatusCode::BAD_GATEWAY, Json(json!({"error": error}))).into_response();
        }
        Ok(Err(error)) => {
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": error.to_string()}))).into_response();
        }
        Err(_) => {
            return (StatusCode::GATEWAY_TIMEOUT, Json(json!({"error": "음성합성 시간 초과"}))).into_response();
        }
    }
    state.store.audit("voice.speak", json!({"elapsedMs": started.elapsed().as_millis() as u64, "chars": text.chars().count()}));
    match std::fs::read(&out) {
        Ok(bytes) => {
            (
                [
                    (header::CONTENT_TYPE, "audio/wav".to_string()),
                    (header::CACHE_CONTROL, "no-store".to_string()),
                    (header::HeaderName::from_static("x-dominion-elapsed-ms"),
                     started.elapsed().as_millis().to_string()),
                ],
                bytes,
            )
                .into_response()
        }
        Err(error) => {
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": error.to_string()}))).into_response()
        }
    }
}

#[cfg(test)]
mod voice_language_tests {
    use super::{english_only_whisper_name, transcription_language, whisper_weight_name, valid_piper_model, piper_voice_language};

    #[test]
    fn only_supported_transcription_languages_are_selected() {
        assert_eq!(transcription_language(None), Some("ko"));
        assert_eq!(transcription_language(Some("ko")), Some("ko"));
        assert_eq!(transcription_language(Some("en")), Some("en"));
        assert_eq!(transcription_language(Some("auto")), None);
        assert_eq!(transcription_language(Some("../en")), None);
    }

    #[test]
    fn piper_voices_use_their_declared_language_instead_of_alphabetical_file_order() {
        let dir=std::env::temp_dir().join(format!("dominion-voice-locale-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let model=dir.join("en_US-lessac-medium.onnx");
        std::fs::write(&model,b"model").unwrap();
        let sidecar=dir.join("en_US-lessac-medium.onnx.json");
        std::fs::write(&sidecar,br#"{"audio":{"sample_rate":22050},"phoneme_type":"espeak","language":{"code":"ko_KR"}}"#).unwrap();
        assert_eq!(piper_voice_language(&model),Some("ko"),"config overrides misleading filename");
        std::fs::write(&sidecar,br#"{"audio":{"sample_rate":22050},"phoneme_type":"espeak","espeak":{"voice":"en-us"}}"#).unwrap();
        assert_eq!(piper_voice_language(&model),Some("en"));
        std::fs::write(&sidecar,br#"{"audio":{"sample_rate":22050},"phoneme_type":"espeak"}"#).unwrap();
        assert_eq!(piper_voice_language(&model),Some("en"),"filename fallback for older metadata");
        std::fs::write(&sidecar,br#"{"audio":{"sample_rate":22050},"phoneme_type":"espeak","language":{"code":"ja_JP"}}"#).unwrap();
        assert_eq!(piper_voice_language(&model),None,"never mislabel Japanese voice as English");
        let _=std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn piper_voices_require_audio_metadata_not_a_random_onnx_sidecar() {
        let dir=std::env::temp_dir().join(format!("dominion-piper-model-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let voice=dir.join("voice.onnx");
        std::fs::write(&voice,b"model").unwrap();
        std::fs::write(dir.join("voice.onnx.json"),b"{\"type\":\"classifier\"}").unwrap();
        assert!(!valid_piper_model(&voice));
        std::fs::write(dir.join("voice.onnx.json"),
            br#"{"audio":{"sample_rate":22050},"phoneme_type":"espeak"}"#).unwrap();
        assert!(valid_piper_model(&voice));
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn whisper_weights_never_confuse_chat_ggml_files_with_speech_models() {
        assert!(whisper_weight_name("ggml-base.bin", "ko"));
        assert!(whisper_weight_name("ggml-large-v3-turbo.bin", "ko"));
        assert!(whisper_weight_name("whisper-small.gguf", "ko"));
        assert!(whisper_weight_name("ggml-base.en.bin", "en"));
        assert!(!whisper_weight_name("ggml-base.en.bin", "ko"));
        assert!(!whisper_weight_name("ggml-qwen3-14b.bin", "ko"));
        assert!(!whisper_weight_name("llama.gguf", "ko"));
        assert!(!whisper_weight_name("whisper-model.txt", "en"));
        assert!(!whisper_weight_name("ggml-malicious.bin", "en"));
    }

    #[test]
    fn multilingual_whisper_models_are_required_for_korean() {
        assert!(english_only_whisper_name("ggml-base.en.bin"));
        assert!(english_only_whisper_name("ggml-large.en-q5_1.bin"));
        assert!(!english_only_whisper_name("ggml-base.bin"));
        assert!(!english_only_whisper_name("whisper-medium.gguf"));
    }
}
