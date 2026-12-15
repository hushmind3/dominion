//! Desktop-side relay bridge (blueprint §2.10 / §8 limit 2).
//!
//! Wires the blind-mailbox relay (`relay_wire`) into the resident
//! inbox/outbox: phone instructions arrive only as sealed envelopes,
//! are opened locally, and enter through the same `ingest_inbox` single
//! entry point as every other trigger (dedupe + expiry included).
//! Reports leave through a durable outbox record first, then the relay;
//! the push-grade rules from `dominion_algorithms::resident` decide
//! whether a report goes now, waits for business hours, or joins the
//! daily summary. The gateway bind stays loopback and the existing
//! `validate_relay` refusal (public exposure / plaintext) gates setup.

use crate::engine::relay_wire::{
    validate_relay_url, DeviceIdentity, PairedEndpoint, RelayClient, RelayMessage,
    ENVELOPE_TTL_SECONDS,
};
use crate::engine::stage_hij;
use crate::state::AppState;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use dominion_algorithms::resident::{
    delivery_for, push_payload_ko, validate_relay, Delivery, RelayConfig, RelayTier, ReportGrade,
};
use serde_json::{json, Value};
const DEVICE_RECORD_ID: &str = "desktop";
const PAIRING_RECORD_ID: &str = "current";
fn now_seconds() -> i64 {
    chrono::Utc::now().timestamp()
}

fn str_field<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}

/// The desktop's long-lived X25519 identity. The secret is stored only
/// vault-sealed; the record holds the public key in the clear.
pub fn desktop_identity(state: &AppState) -> Result<DeviceIdentity, String> {
    if let Some(record) = state
        .store
        .get(crate::kinds::resident::RELAY_DEVICE, DEVICE_RECORD_ID)
    {
        let sealed = str_field(&record, "secretSealed");
        if let Some(plain) = state.vault.open_secret(sealed) {
            let bytes = URL_SAFE_NO_PAD
                .decode(plain.trim())
                .map_err(|_| "기기 키 형식이 깨졌습니다.".to_string())?;
            let secret: [u8; 32] = bytes
                .try_into()
                .map_err(|_| "기기 키 길이가 맞지 않습니다.".to_string())?;
            return Ok(DeviceIdentity::from_secret_bytes(
                str_field(&record, "deviceId").to_string(),
                secret,
            ));
        }
        return Err("기기 키를 열 수 없습니다. 볼트 키가 바뀌었는지 확인하십시오.".into());
    }
    let device_id = format!("desktop-{}", uuid::Uuid::new_v4());
    let identity = DeviceIdentity::generate(device_id.clone());
    let sealed = state
        .vault
        .seal(&URL_SAFE_NO_PAD.encode(identity.secret_bytes()));
    if sealed.is_empty() {
        return Err("기기 키를 봉인하지 못했습니다.".into());
    }
    state
        .store
        .put(
            crate::kinds::resident::RELAY_DEVICE,
            &json!({
                "id": DEVICE_RECORD_ID,
                "deviceId": device_id,
                "publicKey": identity.public_key_b64(),
                "secretSealed": sealed,
                "createdAt": now_seconds(),
            }),
        )
        .ok_or("기기 키 기록에 실패했습니다.")?;
    Ok(identity)
}

/// Gate every relay setup through the blueprint refusal rules before any
/// network call: loopback gateway, no funnel/port-forward, signed +
/// end-to-end-encrypted instructions, no plaintext at the relay, no
/// content in pushes.
fn gate(relay_url: &str) -> Result<(), String> {
    validate_relay_url(relay_url)?;
    let config = RelayConfig {
        tier: Some(RelayTier::OwnRelay),
        gateway_bind: "127.0.0.1".into(),
        public_funnel: false,
        port_forwarded: false,
        instruction_signed: true,
        payload_end_to_end_encrypted: true,
        relay_stores_plaintext: false,
        push_contains_content: false,
        slow_path_derp: false,
    };
    validate_relay(&config).map(|_| ()).map_err(|errors| errors.join(" "))
}

/// Start pairing: register the offer at the relay (hash only) and return
/// the QR payload for the screen. The pairing token is kept vault-sealed
/// locally because message keys are salted with its hash.
pub async fn start_pairing(state: &AppState, relay_url: &str) -> Result<Value, String> {
    gate(relay_url)?;
    let identity = desktop_identity(state)?;
    let (offer, client) = RelayClient::desktop_create_pairing(relay_url, &identity).await?;
    let record = json!({
        "id": PAIRING_RECORD_ID,
        "relayUrl": offer.relay_url,
        "pairingId": offer.pairing_id,
        "desktopId": offer.desktop_id,
        "relayTokenSealed": state.vault.seal(client.relay_token()),
        "pairingTokenSealed": state.vault.seal(&offer.pairing_token),
        "expiresAt": offer.expires_at,
        "claimed": false,
        "peerId": Value::Null,
        "peerPublicKey": Value::Null,
        "lastSeq": 0,
        "createdAt": now_seconds(),
    });
    state
        .store
        .put(crate::kinds::resident::RELAY_PAIRING, &record)
        .ok_or("페어링 기록에 실패했습니다.")?;
    Ok(json!({
        "ok": true,
        "qrPayload": offer.to_qr_payload(),
        "pairingId": offer.pairing_id,
        "expiresAt": offer.expires_at,
        "noteKo": "아래 연결 코드를 폰 앱에 입력하면 연결됩니다. 코드는 10분 뒤 만료되고 한 번만 쓸 수 있습니다. (QR 이미지와 폰 앱은 아직 없습니다.)",
    }))
}

fn pairing_record(state: &AppState) -> Result<Value, String> {
    state
        .store
        .get(crate::kinds::resident::RELAY_PAIRING, PAIRING_RECORD_ID)
        .ok_or_else(|| "아직 폰 페어링이 없습니다. QR부터 띄우십시오.".to_string())
}

fn restore_client(state: &AppState, record: &Value) -> Result<RelayClient, String> {
    let relay_token = state
        .vault
        .open_secret(str_field(record, "relayTokenSealed"))
        .ok_or("중계 토큰을 열 수 없습니다.")?;
    RelayClient::restore(
        str_field(record, "relayUrl"),
        str_field(record, "pairingId").to_string(),
        relay_token,
    )
}

/// Refresh claim state from the relay; once the phone has claimed, the
/// peer key is pinned locally.
pub async fn pairing_status(state: &AppState) -> Result<Value, String> {
    let mut record = pairing_record(state)?;
    let client = restore_client(state, &record)?;
    if let Some((peer_id, peer_key)) = client.peer().await? {
        if let Some(pinned) = record["peerPublicKey"].as_str().filter(|key| !key.is_empty()) {
            if pinned != peer_key { return Err("중계가 처음 연결된 폰과 다른 키를 제시했습니다. 연결을 거부합니다. 다시 페어링하십시오.".into()); } } // pinning
        record["claimed"] = json!(true);
        record["peerId"] = json!(peer_id);
        record["peerPublicKey"] = json!(peer_key);
        let _ = state.store.put(crate::kinds::resident::RELAY_PAIRING, &record);
    }
    Ok(json!({
        "ok": true,
        "claimed": record["claimed"],
        "peerId": record["peerId"],
        "relayUrl": record["relayUrl"],
        "expiresAt": record["expiresAt"],
        "lastSeq": record["lastSeq"],
    }))
}

fn paired_endpoint(state: &AppState, record: &Value) -> Result<PairedEndpoint, String> {
    let peer_id = record["peerId"]
        .as_str()
        .ok_or("아직 폰이 연결 코드를 입력하지 않았습니다.")?;
    let peer_key = record["peerPublicKey"]
        .as_str()
        .ok_or("아직 폰이 연결 코드를 입력하지 않았습니다.")?;
    let pairing_token = state
        .vault
        .open_secret(str_field(record, "pairingTokenSealed"))
        .ok_or("페어링 비밀을 열 수 없습니다.")?;
    PairedEndpoint::new(
        desktop_identity(state)?,
        peer_id.to_string(),
        peer_key,
        str_field(record, "pairingId").to_string(),
        &pairing_token,
    )
}

/// Queue a report for the phone. Durable outbox first (record), relay
/// second (sync): a crash between the two re-sends the same envelope id,
/// which the relay dedupes. Grade decides push timing; the push signal
/// itself carries only a count, never content.
pub fn enqueue_report(state: &AppState, body: &Value) -> Result<Value, String> {
    let text = str_field(body, "text").trim();
    if text.is_empty() {
        return Err("보고 내용이 비어 있습니다.".into());
    }
    let grade = ReportGrade::parse(str_field(body, "grade"));
    let business_hours = body["businessHours"].as_bool().unwrap_or(false);
    let delivery = delivery_for(grade, business_hours);
    let id = format!("report-{}", uuid::Uuid::new_v4());
    let record = json!({
        "id": id,
        "kind": "report",
        "grade": str_field(body, "grade"),
        "gradeKo": grade.label_ko(),
        "text": text,
        "status": match delivery {
            Delivery::DailySummary => "held_daily",
            Delivery::HoldForBusinessHours => "held_business_hours",
            Delivery::PushNow => "pending",
        },
        "pushPayloadKo": if delivery == Delivery::PushNow {
            json!(push_payload_ko(1))
        } else { Value::Null },
        "createdAt": now_seconds(),
        "expiresAt": now_seconds() + ENVELOPE_TTL_SECONDS,
    });
    state
        .store
        .put(crate::kinds::resident::RESIDENT_OUTBOX, &record)
        .ok_or("아웃박스 기록에 실패했습니다.")?;
    Ok(json!({ "ok": true, "record": record }))
}

pub fn list_outbox(state: &AppState) -> Value {
    json!(state.store.all(crate::kinds::resident::RESIDENT_OUTBOX))
}

/// One outbound sync round: flush pending outbox reports as sealed
/// envelopes, then long-poll for phone instructions, open them locally
/// and hand each to the resident inbox (dedupe/expiry there). Returns
/// counts only; instruction text lands in the inbox record, not here.
pub async fn sync_once(state: &AppState, wait_seconds: u64) -> Result<Value, String> {
    // Refresh claim/peer pinning first.
    let _ = pairing_status(state).await?;
    let mut record = pairing_record(state)?;
    let client = restore_client(state, &record)?;
    let endpoint = paired_endpoint(state, &record)?;
    let now = now_seconds();

    let mut sent = 0u64;
    for mut outbox in state.store.all(crate::kinds::resident::RESIDENT_OUTBOX) {
        if outbox["status"] != "pending" {
            continue;
        }
        let message = RelayMessage {
            id: str_field(&outbox, "id").to_string(),
            kind: "report".into(),
            grade: str_field(&outbox, "grade").to_string(),
            risky: false,
            text: str_field(&outbox, "text").to_string(),
            created_at: outbox["createdAt"].as_i64().unwrap_or(now),
            expires_at: outbox["expiresAt"]
                .as_i64()
                .unwrap_or(now + ENVELOPE_TTL_SECONDS),
        };
        let envelope = endpoint.seal(&message)?;
        client.send(&envelope).await?;
        outbox["status"] = json!("sent");
        outbox["sentAt"] = json!(now_seconds());
        let _ = state.store.put(crate::kinds::resident::RESIDENT_OUTBOX, &outbox);
        sent += 1;
    }

    let after = record["lastSeq"].as_u64().unwrap_or(0);
    let (envelopes, next_after) = client.poll(after, wait_seconds.min(25)).await?;
    let mut ingested = 0u64;
    let mut duplicates = 0u64;
    let mut rejected = 0u64;
    for envelope in &envelopes {
        match endpoint.open(envelope) {
            Ok(message) if message.kind == "instruction" => {
                let payload_hash = {
                    use sha2::{Digest, Sha256};
                    let digest = Sha256::digest(message.text.as_bytes());
                    digest.iter().map(|b| format!("{b:02x}")).collect::<String>()
                };
                match stage_hij::ingest_inbox(
                    state,
                    &json!({
                        "source": "phone-relay",
                        "sourceId": message.id,
                        "kind": "instruction",
                        "payloadHash": payload_hash,
                        "grade": message.grade,
                        "risky": message.risky,
                        "expiresAt": message.expires_at,
                        "text": message.text,
                    }),
                ) {
                    Ok(result) => {
                        if result["duplicate"] == true {
                            duplicates += 1;
                        } else {
                            ingested += 1;
                        }
                    }
                    Err(_) => rejected += 1,
                }
            }
            _ => rejected += 1,
        }
    }
    if next_after > after {
        client.ack(next_after).await?;
        record["lastSeq"] = json!(next_after);
        let _ = state.store.put(crate::kinds::resident::RELAY_PAIRING, &record);
    }
    Ok(json!({
        "ok": true,
        "sentReports": sent,
        "receivedEnvelopes": envelopes.len(),
        "ingestedInstructions": ingested,
        "duplicateInstructions": duplicates,
        "rejectedEnvelopes": rejected,
        "lastSeq": next_after,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::engine::relay_wire::{
        relay_server_router, PairingOffer, RelayServerState,
    };
    use crate::vault::Vault;

    fn temp_state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-relay-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let store = Store::open(&cfg.db_path()).unwrap();
        let vault = Vault::open(&cfg.key_path());
        (AppState::new(cfg, store, vault), dir)
    }

    async fn spawn_relay() -> (String, RelayServerState) {
        let relay_state = RelayServerState::new();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let router = relay_server_router(relay_state.clone());
        tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        (format!("http://{addr}"), relay_state)
    }

    /// Full local round trip: QR pairing -> phone instruction -> desktop
    /// inbox -> desktop report -> phone, with the relay holding only
    /// ciphertext throughout.
    #[tokio::test]
    async fn local_round_trip_qr_pairing_e2e_inbox_outbox() {
        let (relay_url, relay_state) = spawn_relay().await;
        let (state, dir) = temp_state();

        // Desktop creates the QR offer; phone scans (parses) and claims.
        let pairing = start_pairing(&state, &relay_url).await.unwrap();
        let qr = pairing["qrPayload"].as_str().unwrap().to_string();
        assert!(qr.starts_with("dominion-pair:v1:"));
        let offer = PairingOffer::from_qr_payload(&qr).unwrap();
        let phone = DeviceIdentity::generate("phone-1");
        let phone_client = RelayClient::phone_claim_pairing(&offer, &phone).await.unwrap();
        let phone_endpoint = PairedEndpoint::new(
            phone.clone(),
            offer.desktop_id.clone(),
            &offer.desktop_public_key,
            offer.pairing_id.clone(),
            &offer.pairing_token,
        )
        .unwrap();

        // Single-use: a second claim with the same QR is refused.
        let intruder = DeviceIdentity::generate("phone-2");
        assert!(RelayClient::phone_claim_pairing(&offer, &intruder).await.is_err());

        // Phone sends an instruction; desktop syncs it into the inbox.
        let secret_instruction = "비밀 지시: 내일 회의 자료를 정리해줘";
        let now = now_seconds();
        let instruction = RelayMessage {
            id: "instr-1".into(),
            kind: "instruction".into(),
            grade: "p1".into(),
            risky: false,
            text: secret_instruction.into(),
            created_at: now,
            expires_at: now + 3600,
        };
        let envelope = phone_endpoint.seal(&instruction).unwrap();
        phone_client.send(&envelope).await.unwrap();
        // Idempotent re-send of the same envelope stores once.
        let dup = phone_client.send(&envelope).await.unwrap();
        assert_eq!(dup["duplicate"], true);
        assert_eq!(relay_state.envelope_count(), 1);

        let sync = sync_once(&state, 0).await.unwrap();
        assert_eq!(sync["ingestedInstructions"], 1);
        assert_eq!(sync["rejectedEnvelopes"], 0);
        let inbox = stage_hij::list_inbox(&state);
        assert_eq!(inbox.as_array().unwrap().len(), 1);
        assert_eq!(inbox[0]["source"], "phone-relay");
        assert_eq!(inbox[0]["status"], "queued");

        // Relay at rest: ciphertext only, no instruction text, no token.
        let dump = relay_state.dump_json();
        assert!(!dump.contains(secret_instruction));
        assert!(!dump.contains(&offer.pairing_token));

        // Desktop queues a P0 report; sync flushes it; phone opens it.
        let secret_report = "비밀 보고: 회의 자료 정리 완료, 증거 3건";
        enqueue_report(&state, &json!({ "text": secret_report, "grade": "p0" })).unwrap();
        let sync = sync_once(&state, 0).await.unwrap();
        assert_eq!(sync["sentReports"], 1);
        let outbox = list_outbox(&state);
        assert_eq!(outbox[0]["status"], "sent");
        let (envelopes, _) = phone_client.poll(0, 0).await.unwrap();
        assert_eq!(envelopes.len(), 1);
        let opened = phone_endpoint.open(&envelopes[0]).unwrap();
        assert_eq!(opened.kind, "report");
        assert_eq!(opened.text, secret_report);
        assert!(!relay_state.dump_json().contains(secret_report));

        // Tampered envelope fails authentication on the phone.
        let mut tampered = envelopes[0].clone();
        let mut bytes = URL_SAFE_NO_PAD.decode(&tampered.ciphertext).unwrap();
        bytes[0] ^= 1;
        tampered.ciphertext = URL_SAFE_NO_PAD.encode(bytes);
        assert!(phone_endpoint.open(&tampered).is_err());

        let _ = std::fs::remove_dir_all(dir);
    }

    async fn spawn_relay_at(
        db_path: &std::path::Path,
    ) -> (String, RelayServerState, tokio::task::JoinHandle<()>) {
        let relay_state = RelayServerState::open(db_path).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let router = relay_server_router(relay_state.clone());
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        (format!("http://{addr}"), relay_state, handle)
    }

    /// Restart survival: claimed pairing, unclaimed offer, undelivered
    /// envelope, wake outbox and seq counter all live in SQLite, so a
    /// relay restart (new process state, new port, same DB file) loses
    /// nothing and never reuses a seq.
    #[tokio::test]
    async fn relay_restart_keeps_pairing_mailbox_wake_and_seq() {
        let dir = std::env::temp_dir().join(format!("dominion-relay-db-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("relay.sqlite3");
        let now = now_seconds();

        // --- First relay lifetime: pair, claim, one undelivered mail.
        let (relay_url, relay_state, handle) = spawn_relay_at(&db_path).await;
        let desktop = DeviceIdentity::generate("desktop-1");
        let (offer, desktop_client) =
            RelayClient::desktop_create_pairing(&relay_url, &desktop).await.unwrap();
        let phone = DeviceIdentity::generate("phone-1");
        let phone_client = RelayClient::phone_claim_pairing(&offer, &phone).await.unwrap();
        let phone_endpoint = PairedEndpoint::new(
            phone.clone(),
            offer.desktop_id.clone(),
            &offer.desktop_public_key,
            offer.pairing_id.clone(),
            &offer.pairing_token,
        )
        .unwrap();
        let desktop_endpoint = PairedEndpoint::new(
            desktop.clone(),
            "phone-1".into(),
            &phone.public_key_b64(),
            offer.pairing_id.clone(),
            &offer.pairing_token,
        )
        .unwrap();

        // Wake long-poll resolves when mail lands, count only.
        let wake_client =
            RelayClient::restore(&relay_url, offer.pairing_id.clone(), desktop_client.relay_token().to_string())
                .unwrap();
        let wake_task = tokio::spawn(async move { wake_client.wait_for_wake(0, 10).await });
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        let secret = "재시작 뒤에도 살아야 하는 지시";
        let instruction = RelayMessage {
            id: "instr-restart-1".into(),
            kind: "instruction".into(),
            grade: "p1".into(),
            risky: false,
            text: secret.into(),
            created_at: now,
            expires_at: now + 3600,
        };
        let sent = phone_client
            .send(&phone_endpoint.seal(&instruction).unwrap())
            .await
            .unwrap();
        assert_eq!(sent["seq"], 1);
        let wake = wake_task.await.unwrap().unwrap();
        assert_eq!(wake["wake"], true);
        assert_eq!(wake["pending"], 1);
        assert_eq!(wake["latestSeq"], 1);
        assert!(!wake.to_string().contains(secret));

        // A second, still-unclaimed offer registered before the restart.
        let (offer2, _desktop_client2) =
            RelayClient::desktop_create_pairing(&relay_url, &desktop).await.unwrap();
        assert_eq!(relay_state.envelope_count(), 1);
        assert!(!relay_state.dump_json().contains(secret));

        // --- Restart: kill the server, reopen the same DB file.
        handle.abort();
        drop(relay_state);
        let (relay_url2, relay_state2, handle2) = spawn_relay_at(&db_path).await;
        assert_eq!(relay_state2.envelope_count(), 1);

        // Claimed pairing still authenticates; peer is still pinned.
        let desktop_client2 = RelayClient::restore(
            &relay_url2,
            offer.pairing_id.clone(),
            desktop_client.relay_token().to_string(),
        )
        .unwrap();
        let peer = desktop_client2.peer().await.unwrap().unwrap();
        assert_eq!(peer.0, "phone-1");

        // Wake outbox survived: pending mail is still signalled.
        let wake = desktop_client2.wait_for_wake(0, 0).await.unwrap();
        assert_eq!(wake["wake"], true);
        assert_eq!(wake["pending"], 1);

        // Undelivered envelope is still there and still opens.
        let (envelopes, next_after) = desktop_client2.poll(0, 0).await.unwrap();
        assert_eq!(envelopes.len(), 1);
        assert_eq!(next_after, 1);
        assert_eq!(desktop_endpoint.open(&envelopes[0]).unwrap().text, secret);

        // Unclaimed offer from before the restart is still claimable
        // (its relay URL is stale after the port change; claim against
        // the new address with the same pairing id + token).
        let mut offer2_moved = offer2.clone();
        offer2_moved.relay_url = relay_url2.clone();
        let phone2 = DeviceIdentity::generate("phone-2");
        RelayClient::phone_claim_pairing(&offer2_moved, &phone2).await.unwrap();

        // Ack settles the wake outbox; next mail continues the seq.
        desktop_client2.ack(1).await.unwrap();
        let wake = desktop_client2.wait_for_wake(1, 0).await.unwrap();
        assert_eq!(wake["wake"], false);
        assert_eq!(wake["pending"], 0);
        let phone_client2 = RelayClient::restore(
            &relay_url2,
            offer.pairing_id.clone(),
            phone_client.relay_token().to_string(),
        )
        .unwrap();
        let instruction2 = RelayMessage {
            id: "instr-restart-2".into(),
            ..instruction.clone()
        };
        let sent2 = phone_client2
            .send(&phone_endpoint.seal(&instruction2).unwrap())
            .await
            .unwrap();
        assert_eq!(sent2["seq"], 2, "seq must not be reused after restart");

        // --- Second restart: acked mail stays gone, unacked stays.
        handle2.abort();
        drop(relay_state2);
        let (relay_url3, relay_state3, handle3) = spawn_relay_at(&db_path).await;
        assert_eq!(relay_state3.envelope_count(), 1);
        let desktop_client3 = RelayClient::restore(
            &relay_url3,
            offer.pairing_id.clone(),
            desktop_client.relay_token().to_string(),
        )
        .unwrap();
        let (envelopes, _) = desktop_client3.poll(1, 0).await.unwrap();
        assert_eq!(envelopes.len(), 1);
        assert_eq!(envelopes[0].seq, 2);
        handle3.abort();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn relay_refuses_plaintext_and_wrong_token_and_public_url() {
        let (relay_url, _relay_state) = spawn_relay().await;
        let (state, dir) = temp_state();

        // Plaintext relay URL (non-loopback HTTP) refused before any call.
        assert!(start_pairing(&state, "http://relay.example.com").await.is_err());

        let pairing = start_pairing(&state, &relay_url).await.unwrap();
        let offer =
            PairingOffer::from_qr_payload(pairing["qrPayload"].as_str().unwrap()).unwrap();

        // Wrong pairing token refused.
        let mut wrong = offer.clone();
        wrong.pairing_token = URL_SAFE_NO_PAD.encode([7u8; 32]);
        let phone = DeviceIdentity::generate("phone-1");
        assert!(RelayClient::phone_claim_pairing(&wrong, &phone).await.is_err());

        // Correct claim, then a plaintext-shaped envelope is refused.
        let phone_client = RelayClient::phone_claim_pairing(&offer, &phone).await.unwrap();
        let http = reqwest::Client::new();
        let response = http
            .post(format!(
                "{relay_url}/relay/v1/pairings/{}/envelopes",
                offer.pairing_id
            ))
            .bearer_auth(phone_client.relay_token())
            .json(&json!({
                "id": "plain-1",
                "pairingId": offer.pairing_id,
                "fromDevice": "phone-1",
                "toDevice": offer.desktop_id,
                "ephemeralPublicKey": phone.public_key_b64(),
                "nonce": URL_SAFE_NO_PAD.encode([0u8; 12]),
                "ciphertext": URL_SAFE_NO_PAD.encode(b"not-really-ciphertext"),
                "createdAt": now_seconds(),
                "expiresAt": now_seconds() + 3600,
                "text": "평문 지시",
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 400);

        // Expired QR payload refused at scan time.
        let mut expired = offer.clone();
        expired.expires_at = now_seconds() - 1;
        assert!(PairingOffer::from_qr_payload(&expired.to_qr_payload()).is_err());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn outbox_grades_hold_non_urgent_reports() {
        let (state, dir) = temp_state();
        let held = enqueue_report(&state, &json!({ "text": "일일 요약", "grade": "p2" })).unwrap();
        assert_eq!(held["record"]["status"], "held_daily");
        assert!(held["record"]["pushPayloadKo"].is_null());
        let urgent = enqueue_report(&state, &json!({ "text": "긴급", "grade": "p0" })).unwrap();
        assert_eq!(urgent["record"]["status"], "pending");
        // Push signal carries a count only, never the content.
        assert_eq!(urgent["record"]["pushPayloadKo"], "결정 1건 대기");
        let _ = std::fs::remove_dir_all(dir);
    }
}
