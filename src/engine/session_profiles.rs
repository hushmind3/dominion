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

/// Agent may only drive a profile that a human has authenticated.
pub fn agent_may_use(data_dir: &Path, id: &str) -> Result<PathBuf, String> {
    match get(data_dir, id) {
        None => Err("세션 프로필을 찾을 수 없습니다.".into()),
        Some(p) if p.state == ProfileState::Active => Ok(profile_dir(data_dir, id)),
        Some(p) if p.state == ProfileState::HandoffWaiting => {
            Err("사람 인증을 기다리는 중입니다.".into())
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
}
