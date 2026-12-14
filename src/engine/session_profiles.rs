//! Named authenticated browser session profiles.
//!
//! Pattern (search round 16): a human signs in once (MFA included) in an
//! isolated named profile; afterwards the agent works in that pre-authenticated
//! session. Credentials and cookies never enter the model context — only the
//! profile id and its state do. MFA / verification screens are a deliberate
//! human checkpoint: the agent requests a handoff, a person completes it, and
//! only then does the profile return to `active`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const HANDOFF_TTL_SECS: i64 = 15 * 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileState {
    /// Created, human has not signed in yet.
    NeedsLogin,
    /// Human signed in; agent may work in this session.
    Active,
    /// Agent hit MFA/verification and is waiting for the human.
    HandoffWaiting,
    /// Session expired or was revoked; human must sign in again.
    Expired,
    /// Site refused automated access (block/challenge). Honest state:
    /// the agent stops instead of retry-spiralling or pretending success.
    Blocked,
}

/// What a page actually was, classified before acting on it (loop19).
/// HTTP 200 can still be a challenge or login wall; classify first so the
/// agent never burns turns hunting elements on an interstitial.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessVerdict {
    Ok,
    LoginWall,
    Challenge,
    Blocked,
    RateLimited,
}

impl AccessVerdict {
    /// Consumer Korean: what happened + what the human does next.
    pub fn message_ko(&self) -> &'static str {
        match self {
            AccessVerdict::Ok => "정상 접속됐어.",
            AccessVerdict::LoginWall => "로그인이 풀렸어. 로그인 창에서 한 번만 다시 로그인해줘.",
            AccessVerdict::Challenge => "사이트가 사람 확인을 요구해. 창에서 확인만 마쳐줘.",
            AccessVerdict::Blocked => "사이트가 자동 접속을 막았어. 같은 방식으로 다시 시도해도 안 돼서 멈췄어.",
            AccessVerdict::RateLimited => "사이트가 너무 잦다고 잠시 막았어. 조금 뒤에 다시 할게.",
        }
    }
}

/// Pure classifier: status + final URL + visible text snippet.
/// Vendor challenge markers win over status; never solves or bypasses.
pub fn classify_access(status: u16, final_url: &str, text: &str) -> AccessVerdict {
    let url = final_url.to_ascii_lowercase();
    let body = text.to_ascii_lowercase();
    let challenge = ["captcha", "are you a robot", "verify you are human",
        "사람인지 확인", "자동입력 방지", "보안문자", "cf-challenge",
        "just a moment", "attention required"]
        .iter().any(|m| body.contains(m));
    if challenge { return AccessVerdict::Challenge; }
    if status == 429 { return AccessVerdict::RateLimited; }
    if status == 401 || url.contains("/login") || url.contains("signin")
        || url.contains("/auth") && body.contains("password") {
        return AccessVerdict::LoginWall;
    }
    if status == 403 || status == 444
        || body.contains("access denied") || body.contains("접근이 차단") {
        return AccessVerdict::Blocked;
    }
    AccessVerdict::Ok
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockRecord {
    pub verdict: AccessVerdict,
    pub at: i64,
    pub message_ko: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Handoff {
    pub reason: String,
    pub requested_at: i64,
    pub deadline: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionProfile {
    pub id: String,
    pub label: String,
    pub origin: String,
    pub state: ProfileState,
    pub created_at: i64,
    pub last_verified_at: Option<i64>,
    pub handoff: Option<Handoff>,
    #[serde(default)]
    pub last_block: Option<BlockRecord>,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !id.starts_with('-')
        && id != "user"
        && id != "managed"
}

pub fn profile_dir(data_dir: &Path, id: &str) -> PathBuf {
    data_dir.join("browser-profiles").join(id)
}

fn store_path(data_dir: &Path) -> PathBuf {
    data_dir.join("session-profiles.json")
}

pub fn load(data_dir: &Path) -> Vec<SessionProfile> {
    let Ok(text) = std::fs::read_to_string(store_path(data_dir)) else {
        return Vec::new();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

fn save(data_dir: &Path, profiles: &[SessionProfile]) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(profiles).map_err(|e| e.to_string())?;
    let tmp = store_path(data_dir).with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, store_path(data_dir)).map_err(|e| e.to_string())
}

/// Expire stale handoffs in place; returns true if anything changed.
fn sweep(profiles: &mut [SessionProfile]) -> bool {
    let t = now();
    let mut changed = false;
    for p in profiles.iter_mut() {
        if p.state == ProfileState::HandoffWaiting {
            if let Some(h) = &p.handoff {
                if t > h.deadline {
                    p.state = ProfileState::Expired;
                    p.handoff = None;
                    changed = true;
                }
            }
        }
    }
    changed
}

pub fn list(data_dir: &Path) -> Vec<SessionProfile> {
    let mut profiles = load(data_dir);
    if sweep(&mut profiles) {
        let _ = save(data_dir, &profiles);
    }
    profiles
}

pub fn create(
    data_dir: &Path,
    id: &str,
    label: &str,
    origin: &str,
) -> Result<SessionProfile, String> {
    if !valid_id(id) {
        return Err("프로필 이름은 소문자·숫자·하이픈만 쓸 수 있습니다.".into());
    }
    if !(origin.starts_with("https://") || origin.starts_with("http://127.0.0.1")) {
        return Err("주소는 https:// 로 시작해야 합니다.".into());
    }
    let mut profiles = load(data_dir);
    if profiles.iter().any(|p| p.id == id) {
        return Err("같은 이름의 프로필이 이미 있습니다.".into());
    }
    let profile = SessionProfile {
        id: id.to_string(),
        label: if label.trim().is_empty() {
            id.to_string()
        } else {
            label.trim().to_string()
        },
        origin: origin.trim_end_matches('/').to_string(),
        state: ProfileState::NeedsLogin,
        created_at: now(),
        last_verified_at: None,
        handoff: None,
        last_block: None,
    };
    std::fs::create_dir_all(profile_dir(data_dir, id)).map_err(|e| e.to_string())?;
    profiles.push(profile.clone());
    save(data_dir, &profiles)?;
    Ok(profile)
}

fn mutate<F>(data_dir: &Path, id: &str, f: F) -> Result<SessionProfile, String>
where
    F: FnOnce(&mut SessionProfile) -> Result<(), String>,
{
    let mut profiles = load(data_dir);
    sweep(&mut profiles);
    let profile = profiles
        .iter_mut()
        .find(|p| p.id == id)
        .ok_or("프로필을 찾을 수 없습니다.")?;
    f(profile)?;
    let out = profile.clone();
    save(data_dir, &profiles)?;
    Ok(out)
}

/// Human finished the first sign-in (or re-sign-in): profile becomes active.
pub fn mark_active(data_dir: &Path, id: &str) -> Result<SessionProfile, String> {
    mutate(data_dir, id, |p| {
        p.state = ProfileState::Active;
        p.last_verified_at = Some(now());
        p.handoff = None;
        p.last_block = None;
        Ok(())
    })
}

/// Record a classified access failure honestly. Login wall / challenge go
/// to human handoff; hard block parks the profile as Blocked (agent stops,
/// no retry spiral); rate limit only records and stays Active for later.
pub fn record_access(
    data_dir: &Path,
    id: &str,
    verdict: AccessVerdict,
) -> Result<SessionProfile, String> {
    if verdict == AccessVerdict::Ok {
        return mark_active(data_dir, id);
    }
    mutate(data_dir, id, |p| {
        p.last_block = Some(BlockRecord {
            verdict,
            at: now(),
            message_ko: verdict.message_ko().to_string(),
        });
        match verdict {
            AccessVerdict::LoginWall | AccessVerdict::Challenge => {
                let t = now();
                p.state = ProfileState::HandoffWaiting;
                p.handoff = Some(Handoff {
                    reason: verdict.message_ko().to_string(),
                    requested_at: t,
                    deadline: t + HANDOFF_TTL_SECS,
                });
            }
            AccessVerdict::Blocked => {
                p.state = ProfileState::Blocked;
                p.handoff = None;
            }
            AccessVerdict::RateLimited | AccessVerdict::Ok => {}
        }
        Ok(())
    })
}

/// Agent hit MFA/verification: pause and ask the human. Only valid from
/// Active or NeedsLogin; the deadline bounds how long the agent waits.
pub fn request_handoff(
    data_dir: &Path,
    id: &str,
    reason: &str,
) -> Result<SessionProfile, String> {
    mutate(data_dir, id, |p| {
        if p.state == ProfileState::Expired {
            return Err("만료된 프로필입니다. 다시 로그인해야 합니다.".into());
        }
        if p.state == ProfileState::Blocked {
            return Err("사이트가 막은 프로필입니다. 다시 로그인해도 같은 방식으로는 안 됩니다.".into());
        }
        let t = now();
        p.state = ProfileState::HandoffWaiting;
        p.handoff = Some(Handoff {
            reason: reason.trim().to_string(),
            requested_at: t,
            deadline: t + HANDOFF_TTL_SECS,
        });
        Ok(())
    })
}

/// Human completed the checkpoint: back to active. Completing without a
/// pending handoff is an error, so a stale click cannot resurrect a session.
pub fn complete_handoff(data_dir: &Path, id: &str) -> Result<SessionProfile, String> {
    mutate(data_dir, id, |p| {
        if p.state != ProfileState::HandoffWaiting {
            return Err("기다리는 인증 요청이 없습니다.".into());
        }
        p.state = ProfileState::Active;
        p.last_verified_at = Some(now());
        p.handoff = None;
        Ok(())
    })
}

/// Revoke: metadata flips to expired. The profile directory (cookies) is
/// left for the user to delete deliberately; we never silently wipe it.
pub fn revoke(data_dir: &Path, id: &str) -> Result<SessionProfile, String> {
    mutate(data_dir, id, |p| {
        p.state = ProfileState::Expired;
        p.handoff = None;
        Ok(())
    })
}

pub fn get(data_dir: &Path, id: &str) -> Option<SessionProfile> {
    list(data_dir).into_iter().find(|p| p.id == id)
}

/// A named profile is bound to its origin: the agent may open the
/// profile's own host (or a subdomain of it), never an arbitrary site
/// with the human's logged-in cookies.
pub fn origin_allowed(profile_origin: &str, url: &str) -> bool {
    fn host(value: &str) -> Option<String> {
        let rest = value.split("://").nth(1).unwrap_or(value);
        let host = rest.split(['/', '?', '#']).next()?.split('@').last()?;
        let host = host.split(':').next()?.trim().to_ascii_lowercase();
        (!host.is_empty()).then_some(host)
    }
    match (host(profile_origin), host(url)) {
        (Some(origin), Some(target)) => {
            target == origin || target.ends_with(&format!(".{origin}"))
        }
        _ => false,
    }
}

/// Agent may only drive a profile that a human has authenticated.
pub fn agent_may_use(data_dir: &Path, id: &str) -> Result<PathBuf, String> {
    match get(data_dir, id) {
        None => Err("세션 프로필을 찾을 수 없습니다.".into()),
        Some(p) if p.state == ProfileState::Active => Ok(profile_dir(data_dir, id)),
        Some(p) if p.state == ProfileState::HandoffWaiting => {
            Err("사람 인증을 기다리는 중입니다.".into())
        }
        Some(p) if p.state == ProfileState::Blocked => {
            Err("사이트가 자동 접속을 막은 프로필입니다.".into())
        }
        Some(_) => Err("아직 로그인되지 않은 프로필입니다. 사람이 먼저 로그인해야 합니다.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "dominion-session-profiles-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn lifecycle_login_handoff_revoke() {
        let dir = tmp();
        let p = create(&dir, "gmail", "Gmail", "https://mail.google.com/").unwrap();
        assert_eq!(p.state, ProfileState::NeedsLogin);
        assert!(agent_may_use(&dir, "gmail").is_err());
        mark_active(&dir, "gmail").unwrap();
        assert!(agent_may_use(&dir, "gmail").is_ok());
        request_handoff(&dir, "gmail", "2단계 인증").unwrap();
        assert!(agent_may_use(&dir, "gmail").is_err());
        complete_handoff(&dir, "gmail").unwrap();
        assert!(agent_may_use(&dir, "gmail").is_ok());
        // Completing twice must fail.
        assert!(complete_handoff(&dir, "gmail").is_err());
        revoke(&dir, "gmail").unwrap();
        assert!(agent_may_use(&dir, "gmail").is_err());
        assert!(request_handoff(&dir, "gmail", "x").is_err());
    }

    #[test]
    fn validation_and_duplicates() {
        let dir = tmp();
        assert!(create(&dir, "Bad Id", "x", "https://a.example").is_err());
        assert!(create(&dir, "user", "x", "https://a.example").is_err());
        assert!(create(&dir, "ok", "x", "http://a.example").is_err());
        create(&dir, "ok", "x", "https://a.example").unwrap();
        assert!(create(&dir, "ok", "y", "https://b.example").is_err());
        assert_eq!(list(&dir).len(), 1);
    }

    #[test]
    fn classify_and_record_block_honestly() {
        assert_eq!(classify_access(200, "https://a.example/home", "환영합니다"), AccessVerdict::Ok);
        assert_eq!(classify_access(200, "https://a.example/login", "비밀번호"), AccessVerdict::LoginWall);
        assert_eq!(classify_access(200, "https://a.example/", "보안문자를 입력하세요"), AccessVerdict::Challenge);
        assert_eq!(classify_access(403, "https://a.example/", ""), AccessVerdict::Blocked);
        assert_eq!(classify_access(429, "https://a.example/", ""), AccessVerdict::RateLimited);
        let dir = tmp();
        create(&dir, "dc", "DC", "https://gall.dcinside.com").unwrap();
        mark_active(&dir, "dc").unwrap();
        let p = record_access(&dir, "dc", AccessVerdict::RateLimited).unwrap();
        assert_eq!(p.state, ProfileState::Active);
        assert!(p.last_block.is_some());
        let p = record_access(&dir, "dc", AccessVerdict::Blocked).unwrap();
        assert_eq!(p.state, ProfileState::Blocked);
        assert!(agent_may_use(&dir, "dc").is_err());
        assert!(request_handoff(&dir, "dc", "x").is_err());
        // Human re-login clears the block record.
        let p = mark_active(&dir, "dc").unwrap();
        assert_eq!(p.state, ProfileState::Active);
        assert!(p.last_block.is_none());
        let p = record_access(&dir, "dc", AccessVerdict::Challenge).unwrap();
        assert_eq!(p.state, ProfileState::HandoffWaiting);
    }

    #[test]
    fn stale_handoff_expires() {
        let dir = tmp();
        create(&dir, "bank", "은행", "https://bank.example").unwrap();
        mark_active(&dir, "bank").unwrap();
        request_handoff(&dir, "bank", "인증").unwrap();
        // Force the deadline into the past.
        let mut profiles = load(&dir);
        profiles[0].handoff.as_mut().unwrap().deadline = now() - 1;
        save(&dir, &profiles).unwrap();
        assert_eq!(list(&dir)[0].state, ProfileState::Expired);
    }

    #[test]
    fn profile_origin_binds_navigation_to_its_own_host() {
        assert!(origin_allowed("https://mail.google.com", "https://mail.google.com/inbox"));
        assert!(origin_allowed("https://google.com", "https://mail.google.com/inbox"));
        assert!(!origin_allowed("https://mail.google.com", "https://evil.example/"));
        assert!(!origin_allowed("https://mail.google.com", "https://mail.google.com.evil.example/"));
        assert!(!origin_allowed("", "https://mail.google.com/"));
    }
}
