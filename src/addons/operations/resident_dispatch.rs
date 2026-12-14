//! Resident inbox consumer: dispatch, report and relay validation split
//! out of stage_hij so that file stays under its ratchet ceiling.
use crate::state::AppState;
use dominion_algorithms::resident::{validate_relay, RelayConfig, RelayTier};
use serde_json::{json, Value};

fn bool_field(value: &Value, key: &str) -> bool {
    value[key].as_bool().unwrap_or(false)
}
fn str_field<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}

/// Consumer for queued resident instructions. Before this existed a
/// phone-relay instruction landed as `queued` and nothing ever ran it:
/// the tick only counted the queue and recorded a model call that never
/// happened. Now a waking tick hands text instructions to the room job
/// queue (the same entry the mobile API uses), marks hash-only timer
/// events as noted, expires stale instructions instead of running them,
/// and leaves a failed dispatch queued with the error recorded so the
/// next tick can retry. At most four instructions dispatch per tick.
pub(crate) fn dispatch_queued<F>(state: &AppState, now: i64, room_id: &str, mut submit: F) -> Value
where
    F: FnMut(&str, &str) -> Result<(), String>,
{
    let mut queued: Vec<Value> = state
        .store
        .all(crate::kinds::resident::RESIDENT_INBOX)
        .into_iter()
        .filter(|record| record["status"] == "queued")
        .collect();
    queued.sort_by_key(|record| record["receivedAt"].as_i64().unwrap_or(0));
    let (mut dispatched, mut noted, mut expired, mut failed) = (0u64, 0u64, 0u64, 0u64);
    for record in queued {
        let mut updated = record.clone();
        if record["expiresAt"].as_i64().is_some_and(|at| at <= now) {
            updated["status"] = json!("expired");
            expired += 1;
        } else {
            match record["text"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
                None => {
                    updated["status"] = json!("noted");
                    noted += 1;
                }
                Some(text) => {
                    if dispatched >= 4 {
                        continue;
                    }
                    match submit(room_id, text) {
                        Ok(()) => {
                            updated["status"] = json!("dispatched");
                            updated["dispatchedAt"] = json!(now);
                            updated["roomId"] = json!(room_id);
                            dispatched += 1;
                        }
                        Err(error) => {
                            updated["dispatchError"] = json!(error);
                            updated["dispatchAttempts"] =
                                json!(record["dispatchAttempts"].as_u64().unwrap_or(0) + 1);
                            failed += 1;
                            let _ = state
                                .store
                                .put(crate::kinds::resident::RESIDENT_INBOX, &updated);
                            // Same room would fail the same way; retry next tick.
                            break;
                        }
                    }
                }
            }
        }
        let _ = state
            .store
            .put(crate::kinds::resident::RESIDENT_INBOX, &updated);
    }
    json!({
        "dispatched": dispatched,
        "noted": noted,
        "expired": expired,
        "failed": failed,
    })
}

pub fn resident_report(state: &AppState) -> Value {
    let inbox = state.store.all(crate::kinds::resident::RESIDENT_INBOX);
    let reports = state.store.all(crate::kinds::resident::RESIDENT_REPORT);
    let silent = reports
        .iter()
        .filter(|report| report["modelCalls"].as_u64() == Some(0))
        .count();
    let model_calls: u64 = reports
        .iter()
        .filter_map(|report| report["modelCalls"].as_u64())
        .sum();
    json!({
        "queued": inbox.iter().filter(|r| r["status"] == "queued").count(),
        "inboxTotal": inbox.len(),
        "ticks": reports.len(),
        "silentTicks": silent,
        "modelCalls": model_calls,
        "summaryKo": format!(
            "대기 {}건 · 점검 {}회(조용한 점검 {}회) · 모델 호출 {}회",
            inbox.iter().filter(|r| r["status"] == "queued").count(),
            reports.len(),
            silent,
            model_calls
        ),
        "recent": reports.into_iter().take(20).collect::<Vec<_>>(),
    })
}

pub fn relay_validate(body: &Value) -> Value {
    let config = RelayConfig {
        tier: match str_field(body, "tier") {
            "mesh" => Some(RelayTier::PrivateMeshDirect),
            "relay" => Some(RelayTier::OwnRelay),
            _ => None,
        },
        gateway_bind: {
            let bind = str_field(body, "gatewayBind");
            if bind.is_empty() { "127.0.0.1".to_string() } else { bind.to_string() }
        },
        public_funnel: bool_field(body, "publicFunnel"),
        port_forwarded: bool_field(body, "portForwarded"),
        instruction_signed: bool_field(body, "instructionSigned"),
        payload_end_to_end_encrypted: bool_field(body, "payloadEndToEndEncrypted"),
        relay_stores_plaintext: bool_field(body, "relayStoresPlaintext"),
        push_contains_content: bool_field(body, "pushContainsContent"),
        slow_path_derp: bool_field(body, "slowPathDerp"),
    };
    match validate_relay(&config) {
        Ok(notes) => json!({
            "ok": true,
            "tierKo": config.tier.map(|tier| tier.label_ko()),
            "notesKo": notes,
            "phoneSurfaceKo": "폰은 결정 표면입니다: 승인 대기, 진행 중 임무, 증거 있는 최근 결과, 빠른 지시만 둡니다.",
        }),
        Err(errors) => json!({"ok": false, "errorsKo": errors}),
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    fn test_state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-stage-hij-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let store = crate::db::Store::open(&config.db_path()).unwrap();
        let vault = crate::vault::Vault::open(&config.key_path());
        (AppState::new(config, store, vault), dir)
    }

    #[test]
    fn queued_instructions_dispatch_expire_and_note() {
        let (state, dir) = test_state();
        let now = crate::addons::stage_hij::now_seconds();
        for body in [
            json!({"source": "phone", "sourceId": "a", "kind": "instruction", "text": "보고서 써줘"}),
            json!({"source": "timer", "sourceId": "b", "kind": "schedule"}),
            json!({"source": "phone", "sourceId": "c", "kind": "instruction", "text": "늦은 지시", "expiresAt": now + 10}),
        ] {
            crate::addons::stage_hij::ingest_inbox(&state, &body).unwrap();
        }
        let mut submitted = Vec::new();
        let result = dispatch_queued(&state, now + 20, "assistant", |room, text| {
            submitted.push((room.to_string(), text.to_string()));
            Ok(())
        });
        assert_eq!(result["dispatched"], 1);
        assert_eq!(result["noted"], 1);
        assert_eq!(result["expired"], 1);
        assert_eq!(submitted, vec![("assistant".to_string(), "보고서 써줘".to_string())]);
        let statuses: Vec<String> = state
            .store
            .all(crate::kinds::resident::RESIDENT_INBOX)
            .iter()
            .map(|r| r["status"].as_str().unwrap_or_default().to_string())
            .collect();
        assert!(!statuses.iter().any(|s| s == "queued"), "{statuses:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn failed_dispatch_stays_queued_with_error() {
        let (state, dir) = test_state();
        crate::addons::stage_hij::ingest_inbox(
            &state,
            &json!({"source": "phone", "sourceId": "x", "kind": "instruction", "text": "해줘"}),
        )
        .unwrap();
        let result = dispatch_queued(&state, crate::addons::stage_hij::now_seconds(), "missing", |_, _| {
            Err("회의실을 찾을 수 없습니다.".to_string())
        });
        assert_eq!(result["failed"], 1);
        let record = &state.store.all(crate::kinds::resident::RESIDENT_INBOX)[0];
        assert_eq!(record["status"], "queued");
        assert_eq!(record["dispatchAttempts"], 1);
        assert!(record["dispatchError"].as_str().is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

}
