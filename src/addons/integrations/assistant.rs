//! Personal-assistant layer: local calendar + ICS subscriptions, reminders
//! backed by the durable job queue, and truthful status of connected services.
//! Secrets (mail app passwords, site passwords, feed URLs) stay in Vault.
use crate::state::AppState;
use chrono::{
    DateTime, Datelike, Duration as ChronoDuration, FixedOffset, Local, NaiveDate, NaiveDateTime,
    TimeZone, Utc, Weekday,
};
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::net::IpAddr;
use std::time::Duration;

const MAX_ICS_BYTES: usize = 2_000_000;
const MAX_FEED_EVENTS: usize = 2_000;

fn format_utc(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn parse_local_timestamp(input: &str) -> Result<DateTime<Utc>, String> {
    let text = input.trim();
    if text.is_empty() {
        return Err("시간을 입력하세요.".into());
    }
    if let Ok(parsed) = DateTime::parse_from_rfc3339(text) {
        return Ok(parsed.with_timezone(&Utc));
    }
    let naive = NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M"))
        .map_err(|_| "시간은 2026-12-30T15:00 같은 형식이어야 합니다.".to_string())?;
    let local = Local
        .from_local_datetime(&naive)
        .single()
        .or_else(|| Local.from_local_datetime(&naive).earliest())
        .ok_or("현지 시간을 변환하지 못했습니다.")?;
    Ok(local.with_timezone(&Utc))
}

fn clean_text(value: Option<&Value>, label: &str, max: usize, required: bool) -> Result<String, String> {
    let text = value.and_then(Value::as_str).unwrap_or("").trim().to_string();
    if required && text.is_empty() {
        return Err(format!("{label}을(를) 입력하세요."));
    }
    if text.chars().count() > max {
        return Err(format!("{label}은(는) {max}자 이내여야 합니다."));
    }
    if text.chars().any(|character| character == '\0') {
        return Err(format!("{label}에 사용할 수 없는 문자가 있습니다."));
    }
    Ok(text)
}

// ---------------------------------------------------------------------------
// Calendar events
// ---------------------------------------------------------------------------

fn public_event(record: &Value) -> Value {
    json!({
        "id": record["id"],
        "title": record["title"],
        "startsAt": record["startsAt"],
        "endsAt": record["endsAt"],
        "allDay": record["allDay"].as_bool().unwrap_or(false),
        "location": record["location"].as_str().unwrap_or(""),
        "notes": record["notes"].as_str().unwrap_or(""),
        "source": record["source"].as_str().unwrap_or("local"),
        "feedId": record["feedId"],
        "createdAt": record["createdAt"],
        "updatedAt": record["updatedAt"],
    })
}

pub fn list_events(
    state: &AppState,
    from: Option<&str>,
    to: Option<&str>,
    query: Option<&str>,
) -> Vec<Value> {
    let from_dt = from.and_then(|value| parse_local_timestamp(value).ok());
    let to_dt = to.and_then(|value| parse_local_timestamp(value).ok());
    let needle = query.unwrap_or("").trim().to_lowercase();
    let mut rows: Vec<Value> = state
        .store
        .all(crate::kinds::personal::CALENDAR_EVENT)
        .into_iter()
        .filter(|record| {
            let starts = record["startsAt"]
                .as_str()
                .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
                .map(|value| value.with_timezone(&Utc));
            if let Some(from) = from_dt {
                if starts.is_none_or(|start| start < from) {
                    return false;
                }
            }
            if let Some(to) = to_dt {
                let ends = record["endsAt"]
                    .as_str()
                    .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
                    .map(|value| value.with_timezone(&Utc))
                    .or(starts);
                if ends.is_none_or(|end| end > to) {
                    return false;
                }
            }
            if needle.is_empty() {
                return true;
            }
            let haystack = format!(
                "{} {} {}",
                record["title"].as_str().unwrap_or(""),
                record["location"].as_str().unwrap_or(""),
                record["notes"].as_str().unwrap_or("")
            )
            .to_lowercase();
            haystack.contains(&needle)
        })
        .collect();
    rows.sort_by(|left, right| {
        left["startsAt"]
            .as_str()
            .unwrap_or("")
            .cmp(right["startsAt"].as_str().unwrap_or(""))
    });
    rows
}

pub fn save_event(state: &AppState, body: &Value) -> Result<Value, String> {
    let id = body["id"].as_str().filter(|value| !value.is_empty());
    let existing = match id {
        Some(id) => Some(
            state
                .store
                .get(crate::kinds::personal::CALENDAR_EVENT, id)
                .ok_or("수정할 일정을 찾을 수 없습니다.".to_string())?,
        ),
        None => None,
    };
    if existing
        .as_ref()
        .is_some_and(|record| record["source"].as_str() == Some("ics"))
    {
        return Err("구독 캘린더 일정은 여기서 수정할 수 없습니다.".into());
    }
    let title = clean_text(body.get("title"), "일정 제목", 200, true)?;
    let starts_raw = body["startsAt"].as_str().ok_or("일정 시작 시간을 입력하세요.")?;
    let starts = parse_local_timestamp(starts_raw)?;
    let ends = match body["endsAt"].as_str().map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => {
            let ends = parse_local_timestamp(value)?;
            if ends < starts {
                return Err("일정 종료 시간은 시작 시간보다 빨라야 하지 않습니다.".into());
            }
            Some(format_utc(ends))
        }
        None => None,
    };
    let location = clean_text(body.get("location"), "장소", 300, false)?;
    let notes = clean_text(body.get("notes"), "메모", 4000, false)?;
    let now = format_utc(Utc::now());
    let id_owned = existing
        .as_ref()
        .and_then(|record| record["id"].as_str().map(str::to_string))
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let record = json!({
        "id": id_owned,
        "title": title,
        "startsAt": format_utc(starts),
        "endsAt": ends,
        "allDay": body["allDay"].as_bool().unwrap_or(false),
        "location": location,
        "notes": notes,
        "source": "local",
        "createdAt": existing.as_ref()
            .and_then(|record| record["createdAt"].as_str().map(str::to_string))
            .unwrap_or_else(|| now.clone()),
        "updatedAt": now,
    });
    let saved = state
        .store
        .put(crate::kinds::personal::CALENDAR_EVENT, &record)
        .ok_or("일정을 저장하지 못했습니다.".to_string())?;
    state.store.audit("assistant.event_saved", json!({"id": saved["id"], "title": saved["title"]}));
    Ok(public_event(&saved))
}

pub fn delete_event(state: &AppState, id: &str) -> Result<bool, String> {
    if id.trim().is_empty() {
        return Err("삭제할 일정 ID가 필요합니다.".into());
    }
    let removed = state.store.remove(crate::kinds::personal::CALENDAR_EVENT, id);
    if removed {
        state.store.audit("assistant.event_removed", json!({"id": id}));
    }
    Ok(removed)
}

// ---------------------------------------------------------------------------
// ICS subscriptions
// ---------------------------------------------------------------------------

fn validate_feed_url(input: &str) -> Result<String, String> {
    let url = reqwest::Url::parse(input.trim()).map_err(|_| "캘린더 주소 형식이 올바르지 않습니다.".to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("캘린더 주소는 http 또는 https여야 합니다.".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("캘린더 주소에 사용자 인증 정보를 넣을 수 없습니다.".into());
    }
    let host = url.host_str().ok_or("캘린더 주소에 호스트가 없습니다.")?.to_ascii_lowercase();
    let blocked_name = host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local");
    let blocked_ip = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
        .map(|address| match address {
            IpAddr::V4(ip) => {
                ip.is_loopback() || ip.is_private() || ip.is_link_local()
                    || ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast()
            }
            IpAddr::V6(ip) => {
                let first = ip.segments()[0];
                ip.is_loopback() || ip.is_unspecified()
                    || (first & 0xfe00) == 0xfc00
                    || (first & 0xffc0) == 0xfe80
            }
        })
        .unwrap_or(false);
    if blocked_name || blocked_ip {
        return Err("로컬·사설 네트워크 주소는 캘린더 구독에 사용할 수 없습니다.".into());
    }
    Ok(url.to_string())
}

fn public_feed(state: &AppState, record: &Value) -> Value {
    let id = record["id"].as_str().unwrap_or("");
    let event_count = state
        .store
        .all(crate::kinds::personal::CALENDAR_EVENT)
        .iter()
        .filter(|event| event["feedId"].as_str() == Some(id))
        .count();
    json!({
        "id": record["id"],
        "name": record["name"],
        "hasUrl": record["urlSealed"].as_str().is_some_and(|value| !value.is_empty()),
        "eventCount": event_count,
        "lastSyncedAt": record["lastSyncedAt"],
        "lastError": record["lastError"],
        "createdAt": record["createdAt"],
        "updatedAt": record["updatedAt"],
    })
}

pub fn list_feeds(state: &AppState) -> Vec<Value> {
    state
        .store
        .all(crate::kinds::personal::CALENDAR_FEED)
        .iter()
        .map(|record| public_feed(state, record))
        .collect()
}

pub fn save_feed(state: &AppState, body: &Value) -> Result<Value, String> {
    let id = body["id"].as_str().filter(|value| !value.is_empty());
    let existing = match id {
        Some(id) => Some(
            state
                .store
                .get(crate::kinds::personal::CALENDAR_FEED, id)
                .ok_or("수정할 캘린더 구독을 찾을 수 없습니다.".to_string())?,
        ),
        None => None,
    };
    let name = clean_text(body.get("name"), "캘린더 이름", 100, true)?;
    let url_sealed = match body["url"].as_str().map(str::trim).filter(|value| !value.is_empty()) {
        Some(url) => {
            let validated = validate_feed_url(url)?;
            let sealed = state.vault.seal(&validated);
            if sealed.is_empty() {
                return Err("캘린더 주소를 암호화하지 못했습니다.".into());
            }
            sealed
        }
        None => existing
            .as_ref()
            .and_then(|record| record["urlSealed"].as_str().map(str::to_string))
            .ok_or("캘린더 구독 주소를 입력하세요.".to_string())?,
    };
    let now = format_utc(Utc::now());
    let record = json!({
        "id": existing.as_ref()
            .and_then(|record| record["id"].as_str().map(str::to_string))
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
        "name": name,
        "urlSealed": url_sealed,
        "lastSyncedAt": existing.as_ref().and_then(|record| record.get("lastSyncedAt").cloned()).unwrap_or(Value::Null),
        "lastError": existing.as_ref().and_then(|record| record.get("lastError").cloned()).unwrap_or(Value::Null),
        "createdAt": existing.as_ref()
            .and_then(|record| record["createdAt"].as_str().map(str::to_string))
            .unwrap_or_else(|| now.clone()),
        "updatedAt": now,
    });
    let saved = state
        .store
        .put(crate::kinds::personal::CALENDAR_FEED, &record)
        .ok_or("캘린더 구독을 저장하지 못했습니다.".to_string())?;
    state.store.audit("assistant.feed_saved", json!({"id": saved["id"], "name": saved["name"]}));
    Ok(public_feed(state, &saved))
}

fn update_feed_sync_state(state: &AppState, id: &str, synced_at: Option<String>, error: Option<String>) -> Option<Value> {
    let record = state.store.get(crate::kinds::personal::CALENDAR_FEED, id)?;
    state.store.mutate_record(crate::kinds::personal::CALENDAR_FEED, id, record, |row| {
        if let Some(at) = synced_at {
            row["lastSyncedAt"] = json!(at);
        }
        match error {
            Some(message) => row["lastError"] = json!(message),
            None => { if let Some(map) = row.as_object_mut() { map.remove("lastError"); } }
        }
        row["updatedAt"] = json!(format_utc(Utc::now()));
        Ok(Vec::new())
    }).ok()
}

pub fn delete_feed(state: &AppState, id: &str) -> Result<bool, String> {
    if id.trim().is_empty() {
        return Err("삭제할 캘린더 구독 ID가 필요합니다.".into());
    }
    let removed = state.store.remove(crate::kinds::personal::CALENDAR_FEED, id);
    if removed {
        for event in state.store.all(crate::kinds::personal::CALENDAR_EVENT) {
            if event["feedId"].as_str() == Some(id) {
                if let Some(event_id) = event["id"].as_str() {
                    state.store.remove(crate::kinds::personal::CALENDAR_EVENT, event_id);
                }
            }
        }
        state.store.audit("assistant.feed_removed", json!({"id": id}));
    }
    Ok(removed)
}

struct ParsedEvent {
    uid: String,
    title: String,
    starts_at: String,
    ends_at: Option<String>,
    all_day: bool,
    location: String,
    notes: String,
}

fn unescape_ics(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(character) = chars.next() {
        if character == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(',') => out.push(','),
                Some(';') => out.push(';'),
                Some('\\') => out.push('\\'),
                Some(other) => { out.push('\\'); out.push(other); }
                None => out.push('\\'),
            }
        } else {
            out.push(character);
        }
    }
    out.trim().to_string()
}

fn parse_ics_time(value: &str, params: &std::collections::HashMap<String, String>) -> Result<(DateTime<Utc>, bool), String> {
    let value = value.trim();
    let date_only = params.get("VALUE").is_some_and(|kind| kind.eq_ignore_ascii_case("DATE")) || value.len() == 8;
    if date_only {
        let date = NaiveDate::parse_from_str(value, "%Y%m%d").map_err(|_| "캘린더 날짜 형식 오류".to_string())?;
        let midnight = date.and_hms_opt(0, 0, 0).ok_or("캘린더 날짜 범위 오류")?;
        return Ok((Utc.from_utc_datetime(&midnight), true));
    }
    if let Some(stripped) = value.strip_suffix('Z').or_else(|| value.strip_suffix('z')) {
        let naive = NaiveDateTime::parse_from_str(stripped, "%Y%m%dT%H%M%S")
            .or_else(|_| NaiveDateTime::parse_from_str(stripped, "%Y%m%dT%H%M"))
            .map_err(|_| "캘린더 시간 형식 오류".to_string())?;
        return Ok((Utc.from_utc_datetime(&naive), false));
    }
    let naive = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S")
        .or_else(|_| NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M"))
        .map_err(|_| "캘린더 시간 형식 오류".to_string())?;
    let tzid = params.get("TZID").map(|zone| zone.trim_matches('"')).unwrap_or("");
    let seoul = FixedOffset::east_opt(9 * 3600).unwrap();
    let converted = if tzid.eq_ignore_ascii_case("Asia/Seoul") || tzid.eq_ignore_ascii_case("Seoul")
        || tzid.eq_ignore_ascii_case("KST") {
        seoul.from_local_datetime(&naive).single().map(|value| value.with_timezone(&Utc))
    } else if tzid.eq_ignore_ascii_case("UTC") || tzid.eq_ignore_ascii_case("GMT") || tzid.eq_ignore_ascii_case("Etc/UTC") {
        Some(Utc.from_utc_datetime(&naive))
    } else {
        Local.from_local_datetime(&naive).earliest().map(|value| value.with_timezone(&Utc))
    };
    converted.map(|utc| (utc, false)).ok_or_else(|| "캘린더 시간대를 변환하지 못했습니다.".to_string())
}

fn parse_ics(bytes: &[u8]) -> Vec<ParsedEvent> {
    let text = String::from_utf8_lossy(bytes).replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        if (raw.starts_with(' ') || raw.starts_with('\t')) && !lines.is_empty() {
            if let Some(last) = lines.last_mut() {
                last.push_str(&raw[1..]);
            }
        } else {
            lines.push(raw.to_string());
        }
    }
    let mut events = Vec::new();
    let mut inside = false;
    let mut properties: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut params: std::collections::HashMap<String, std::collections::HashMap<String, String>> =
        std::collections::HashMap::new();
    for line in lines {
        let upper = line.to_ascii_uppercase();
        if upper.starts_with("BEGIN:VEVENT") {
            inside = true;
            properties.clear();
            params.clear();
            continue;
        }
        if upper.starts_with("END:VEVENT") {
            if inside {
                if let Some(start_raw) = properties.get("DTSTART") {
                    let start_params = params.get("DTSTART").cloned().unwrap_or_default();
                    if let Ok((starts, all_day)) = parse_ics_time(start_raw, &start_params) {
                        let ends_at = properties.get("DTEND").and_then(|end_raw| {
                            let end_params = params.get("DTEND").cloned().unwrap_or_default();
                            parse_ics_time(end_raw, &end_params).ok().map(|(end, _)| format_utc(end))
                        });
                        let title = properties
                            .get("SUMMARY")
                            .map(|value| unescape_ics(value))
                            .filter(|value| !value.is_empty())
                            .unwrap_or_else(|| "(제목 없음)".to_string());
                        let starts_at = format_utc(starts);
                        let uid = properties
                            .get("UID")
                            .map(|value| unescape_ics(value))
                            .filter(|value| !value.is_empty())
                            .unwrap_or_else(|| format!("{starts_at}|{title}"));
                        events.push(ParsedEvent {
                            uid,
                            title: title.chars().take(200).collect(),
                            starts_at,
                            ends_at,
                            all_day,
                            location: properties.get("LOCATION").map(|value| unescape_ics(value)).unwrap_or_default().chars().take(300).collect(),
                            notes: properties.get("DESCRIPTION").map(|value| unescape_ics(value)).unwrap_or_default().chars().take(4000).collect(),
                        });
                        if events.len() >= MAX_FEED_EVENTS {
                            break;
                        }
                    }
                }
            }
            inside = false;
            continue;
        }
        if !inside {
            continue;
        }
        if let Some((key_part, value)) = line.split_once(':') {
            let mut pieces = key_part.split(';');
            let key = pieces.next().unwrap_or("").trim().to_ascii_uppercase();
            if key.is_empty() {
                continue;
            }
            let map = params.entry(key.clone()).or_default();
            for piece in pieces {
                if let Some((name, value)) = piece.split_once('=') {
                    map.insert(name.trim().to_ascii_uppercase(), value.trim().to_string());
                }
            }
            if matches!(key.as_str(), "DTSTART" | "DTEND" | "SUMMARY" | "LOCATION" | "DESCRIPTION" | "UID") {
                properties.insert(key, value.to_string());
            }
        }
    }
    events
}

async fn fetch_ics(url: &str) -> Result<Vec<ParsedEvent>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("too many redirects");
            }
            match validate_feed_url(attempt.url().as_str()) {
                Ok(_) => attempt.follow(),
                Err(message) => attempt.error(message),
            }
        }))
        .build()
        .map_err(|_| "캘린더 연결을 준비하지 못했습니다.".to_string())?;
    let response = client
        .get(url)
        .header(reqwest::header::USER_AGENT, "dominion-calendar")
        .send()
        .await
        .map_err(|_| "캘린더 주소에 연결하지 못했습니다. 인터넷 연결과 주소를 확인하세요.".to_string())?;
    if !response.status().is_success() {
        return Err(format!("캘린더 서버가 HTTP {}를 반환했습니다.", response.status().as_u16()));
    }
    let mut bytes = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| "캘린더 파일을 읽는 중 연결이 끊겼습니다.".to_string())?;
        if bytes.len() + chunk.len() > MAX_ICS_BYTES {
            return Err("캘린더 파일이 너무 큽니다(2MB 이하만 지원).".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let events = parse_ics(&bytes);
    if events.len() >= MAX_FEED_EVENTS {
        return Err(format!("캘린더 일정이 너무 많습니다(최대 {MAX_FEED_EVENTS}개)."));
    }
    Ok(events)
}

pub async fn sync_feed(state: &AppState, id: &str) -> Result<Value, String> {
    let record = state
        .store
        .get(crate::kinds::personal::CALENDAR_FEED, id)
        .ok_or("캘린더 구독을 찾을 수 없습니다.".to_string())?;
    let sealed = record["urlSealed"].as_str().ok_or("저장된 캘린더 주소가 없습니다.")?;
    let url = state
        .vault
        .open_secret(sealed)
        .ok_or("캘린더 주소를 복호화하지 못했습니다. 금고 키를 확인하세요.".to_string())?;
    let events = match fetch_ics(&url).await {
        Ok(events) => events,
        Err(error) => {
            update_feed_sync_state(state, id, None, Some(error.clone()));
            return Err(format!("캘린더를 불러오지 못했습니다: {error}"));
        }
    };
    for event in state.store.all(crate::kinds::personal::CALENDAR_EVENT) {
        if event["feedId"].as_str() == Some(id) {
            if let Some(event_id) = event["id"].as_str() {
                state.store.remove(crate::kinds::personal::CALENDAR_EVENT, event_id);
            }
        }
    }
    let now = format_utc(Utc::now());
    for parsed in &events {
        let record = json!({
            "id": uuid::Uuid::new_v4().to_string(),
            "title": parsed.title,
            "startsAt": parsed.starts_at,
            "endsAt": parsed.ends_at,
            "allDay": parsed.all_day,
            "location": parsed.location,
            "notes": parsed.notes,
            "source": "ics",
            "feedId": id,
            "externalUid": parsed.uid,
            "createdAt": now,
            "updatedAt": now,
        });
        state.store.put(crate::kinds::personal::CALENDAR_EVENT, &record);
    }
    let saved = update_feed_sync_state(state, id, Some(now.clone()), None)
        .ok_or("캘린더 동기화 상태를 저장하지 못했습니다.".to_string())?;
    state.store.audit("assistant.feed_synced", json!({"id": id, "events": events.len()}));
    Ok(json!({
        "ok": true,
        "feed": public_feed(state, &saved),
        "imported": events.len(),
    }))
}

// ---------------------------------------------------------------------------
// Reminders / scheduled assistant tasks (infrastructure::AUTOMATION)
// ---------------------------------------------------------------------------

fn parse_hhmm(value: &str) -> Result<(u32, u32), String> {
    let (hour, minute) = value
        .trim()
        .split_once(':')
        .ok_or("시간은 08:00 같은 24시간 형식이어야 합니다.".to_string())?;
    let hour = hour.parse::<u32>().map_err(|_| "시간 형식이 올바르지 않습니다.".to_string())?;
    let minute = minute.parse::<u32>().map_err(|_| "시간 형식이 올바르지 않습니다.".to_string())?;
    if hour >= 24 || minute >= 60 {
        return Err("시간은 00:00~23:59 범위여야 합니다.".into());
    }
    Ok((hour, minute))
}

fn schedule_label(repeat: &str, at: Option<&str>, time: Option<&str>) -> String {
    match repeat {
        "daily" => format!("매일 {}", time.unwrap_or("")),
        "weekdays" => format!("평일 {}", time.unwrap_or("")),
        "once" => match at.and_then(|value| parse_local_timestamp(value).ok()) {
            Some(when) => format!("한 번 · {}", when.with_timezone(&Local).format("%Y-%m-%d %H:%M")),
            None => "한 번".to_string(),
        },
        other => other.to_string(),
    }
}

fn compute_next_at(
    repeat: &str,
    at: Option<&str>,
    time: Option<&str>,
    now: DateTime<Utc>,
) -> Result<String, String> {
    match repeat {
        "once" => {
            let raw = at.ok_or("한 번 실행할 날짜와 시간(at)을 입력하세요.".to_string())?;
            Ok(format_utc(parse_local_timestamp(raw)?))
        }
        "daily" | "weekdays" => {
            let raw_time = time.ok_or("실행 시각(time, 예: 08:00)을 입력하세요.".to_string())?;
            let (hour, minute) = parse_hhmm(raw_time)?;
            let local_now = now.with_timezone(&Local);
            for offset in 0..=8 {
                let date = (local_now + ChronoDuration::days(offset)).date_naive();
                if repeat == "weekdays" && matches!(date.weekday(), Weekday::Sat | Weekday::Sun) {
                    continue;
                }
                let Some(naive) = date.and_hms_opt(hour, minute, 0) else { continue };
                let Some(candidate) = Local.from_local_datetime(&naive).earliest() else { continue };
                let utc = candidate.with_timezone(&Utc);
                if utc > now {
                    return Ok(format_utc(utc));
                }
            }
            Err("다음 실행 시간을 계산하지 못했습니다.".into())
        }
        _ => Err("repeat는 once, daily, weekdays 중 하나여야 합니다.".into()),
    }
}

fn automation_job_input(record: &Value) -> Value {
    let name = record["name"].as_str().unwrap_or("예약 작업");
    let prompt = record["prompt"].as_str().unwrap_or("");
    let mut input = json!({
        "prompt": format!("[예약 작업: {name}]\n{prompt}"),
        "toolsEnabled": true,
        "automationId": record["id"],
        "automationName": name,
    });
    for key in ["agentId", "providerId", "model"] {
        if let Some(value) = record[key].as_str().filter(|value| !value.is_empty()) {
            input[key] = json!(value);
        }
    }
    input
}

fn public_automation(state: &AppState, record: &Value) -> Value {
    let mut value = record.clone();
    if let Some(job_id) = record["lastJobId"].as_str() {
        if let Some(job) = state.store.get(crate::kinds::job::JOB, job_id) {
            value["lastStatus"] = job["status"].clone();
            value["lastJobError"] = job["error"].clone();
            if let Some(answer) = job.pointer("/result/answer").and_then(Value::as_str) {
                value["lastAnswer"] = json!(answer.chars().take(600).collect::<String>());
            } else if let Some(message) = job.pointer("/result/message").and_then(Value::as_str) {
                value["lastAnswer"] = json!(message.chars().take(600).collect::<String>());
            }
        }
    }
    value
}

pub fn list_automations(state: &AppState) -> Vec<Value> {
    let mut rows: Vec<Value> = state
        .store
        .all(crate::kinds::infrastructure::AUTOMATION)
        .iter()
        .map(|record| public_automation(state, record))
        .collect();
    rows.sort_by(|left, right| {
        right["enabled"].as_bool().unwrap_or(false)
            .cmp(&left["enabled"].as_bool().unwrap_or(false))
            .then_with(|| {
                left["nextAt"].as_str().unwrap_or("").cmp(right["nextAt"].as_str().unwrap_or(""))
            })
    });
    rows
}

pub fn save_automation(state: &AppState, body: &Value) -> Result<Value, String> {
    let id = body["id"].as_str().filter(|value| !value.is_empty());
    let existing = match id {
        Some(id) => Some(
            state
                .store
                .get(crate::kinds::infrastructure::AUTOMATION, id)
                .ok_or("수정할 예약 작업을 찾을 수 없습니다.".to_string())?,
        ),
        None => None,
    };
    let pick = |key: &str| -> Option<Value> {
        body.get(key).cloned().or_else(|| existing.as_ref().and_then(|record| record.get(key).cloned()))
    };
    let name = clean_text(pick("name").as_ref(), "예약 작업 이름", 120, true)?;
    let prompt = clean_text(pick("prompt").as_ref(), "실행 지시", 4000, true)?;
    let repeat = pick("repeat").and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_else(|| "once".to_string())
        .to_ascii_lowercase();
    if !matches!(repeat.as_str(), "once" | "daily" | "weekdays") {
        return Err("repeat는 once, daily, weekdays 중 하나여야 합니다.".into());
    }
    let at = pick("at").and_then(|value| value.as_str().map(str::to_string)).filter(|value| !value.trim().is_empty());
    let time = pick("time").and_then(|value| value.as_str().map(str::to_string)).filter(|value| !value.trim().is_empty());
    let enabled = body.get("enabled").and_then(Value::as_bool)
        .or_else(|| existing.as_ref().and_then(|record| record["enabled"].as_bool()))
        .unwrap_or(true);
    let agent_id = pick("agentId").and_then(|value| value.as_str().map(str::to_string)).filter(|value| !value.is_empty());
    if let Some(agent_id) = agent_id.as_deref() {
        if state.store.get(crate::kinds::agent::AGENT, agent_id).is_none() {
            return Err("지정한 에이전트를 찾을 수 없습니다.".into());
        }
    }
    let provider_id = pick("providerId").and_then(|value| value.as_str().map(str::to_string)).filter(|value| !value.is_empty());
    let model = pick("model").and_then(|value| value.as_str().map(str::to_string)).filter(|value| !value.is_empty());
    let next_at = if repeat == "once" {
        let scheduled = compute_next_at(&repeat, at.as_deref(), time.as_deref(), Utc::now())?;
        // Editing a one-shot schedule may be in the past on toggle; keep supplied value.
        scheduled
    } else {
        compute_next_at(&repeat, at.as_deref(), time.as_deref(), Utc::now())?
    };
    let now = format_utc(Utc::now());
    let label = schedule_label(&repeat, at.as_deref(), time.as_deref());
    let id_owned = existing
        .as_ref()
        .and_then(|record| record["id"].as_str().map(str::to_string))
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let mut record = json!({
        "id": id_owned,
        "name": name,
        "prompt": prompt,
        "repeat": repeat,
        "recurrence": repeat,
        "at": at,
        "time": time,
        "nextAt": next_at,
        "enabled": enabled,
        "agentId": agent_id,
        "providerId": provider_id,
        "model": model,
        "when": label,
        "schedule": label,
        "runCount": existing.as_ref().and_then(|record| record["runCount"].as_u64()).unwrap_or(0),
        "lastRunAt": existing.as_ref().and_then(|record| record.get("lastRunAt").cloned()).unwrap_or(Value::Null),
        "lastJobId": existing.as_ref().and_then(|record| record.get("lastJobId").cloned()).unwrap_or(Value::Null),
        "createdAt": existing.as_ref()
            .and_then(|record| record["createdAt"].as_str().map(str::to_string))
            .unwrap_or_else(|| now.clone()),
        "updatedAt": now,
    });
    if let Some(map) = record.as_object_mut() {
        for key in ["agentId", "providerId", "model", "at", "time"] {
            if map.get(key).is_some_and(Value::is_null) {
                map.remove(key);
            }
        }
    }
    let saved = state
        .store
        .put(crate::kinds::infrastructure::AUTOMATION, &record)
        .ok_or("예약 작업을 저장하지 못했습니다.".to_string())?;
    state.store.audit("assistant.automation_saved", json!({"id": saved["id"], "name": saved["name"], "repeat": saved["repeat"]}));
    Ok(public_automation(state, &saved))
}

pub fn delete_automation(state: &AppState, id: &str) -> Result<bool, String> {
    if id.trim().is_empty() {
        return Err("삭제할 예약 작업 ID가 필요합니다.".into());
    }
    let removed = state.store.remove(crate::kinds::infrastructure::AUTOMATION, id);
    if removed {
        state.store.audit("assistant.automation_removed", json!({"id": id}));
    }
    Ok(removed)
}

pub fn run_automation_now(state: &AppState, id: &str) -> Result<Value, String> {
    let record = state
        .store
        .get(crate::kinds::infrastructure::AUTOMATION, id)
        .ok_or("예약 작업을 찾을 수 없습니다.".to_string())?;
    let job_id = format!("automation-now-{}", uuid::Uuid::new_v4());
    let input = automation_job_input(&record);
    let job = crate::engine::jobs::enqueue_once(state, &job_id, "prompt", input)
        .ok_or("예약 작업을 대기열에 넣지 못했습니다.".to_string())?;
    let now = format_utc(Utc::now());
    let updated = state.store.mutate_record(
        crate::kinds::infrastructure::AUTOMATION, id, record, |row| {
            row["lastRunAt"] = json!(now);
            row["lastJobId"] = job["id"].clone();
            row["runCount"] = json!(row["runCount"].as_u64().unwrap_or(0) + 1);
            row["updatedAt"] = json!(now);
            Ok(Vec::new())
        },
    )?;
    state.store.audit("assistant.automation_manual_run", json!({"id": id, "jobId": job["id"]}));
    Ok(json!({"ok": true, "jobId": job["id"], "automation": public_automation(state, &updated)}))
}

/// Claims every due automation atomically and enqueues one durable job per
/// scheduled occurrence. A deterministic job id prevents duplicate runs after
/// a crash between claim and enqueue.
pub fn dispatch_due(state: &AppState, now: DateTime<Utc>) -> Vec<String> {
    if state.maintenance_mode() {
        return Vec::new();
    }
    let mut enqueued = Vec::new();
    for record in state.store.all(crate::kinds::infrastructure::AUTOMATION) {
        if record["enabled"].as_bool() != Some(true) {
            continue;
        }
        let Some(id) = record["id"].as_str().map(str::to_string) else { continue };
        let Some(next_at) = record["nextAt"].as_str().map(str::to_string) else { continue };
        let Ok(due) = parse_local_timestamp(&next_at) else { continue };
        if due > now {
            continue;
        }
        let repeat = record["repeat"].as_str().unwrap_or("once");
        let at = record["at"].as_str();
        let time = record["time"].as_str();
        let new_next = if repeat == "once" {
            None
        } else {
            compute_next_at(repeat, at, time, now).ok()
        };
        let mut claimed_with = None;
        let claimed = state.store.mutate_record(
            crate::kinds::infrastructure::AUTOMATION,
            &id,
            record.clone(),
            |row| {
                if row["enabled"].as_bool() != Some(true)
                    || row["nextAt"].as_str() != Some(next_at.as_str())
                {
                    return Err("이미 처리된 예약 작업입니다.".into());
                }
                row["lastRunAt"] = json!(format_utc(now));
                row["runCount"] = json!(row["runCount"].as_u64().unwrap_or(0) + 1);
                match &new_next {
                    Some(next) => row["nextAt"] = json!(next),
                    None => row["enabled"] = json!(false),
                }
                row["updatedAt"] = json!(format_utc(now));
                claimed_with = Some(row.clone());
                Ok(Vec::new())
            },
        );
        let Ok(claimed) = claimed else { continue };
        let job_id = format!("automation-{}-{}", id, due.timestamp_millis());
        let input = automation_job_input(&claimed);
        match crate::engine::jobs::enqueue_once(state, &job_id, "prompt", input) {
            Some(job) => {
                if let Some(mut saved) = Some(claimed.clone()) {
                    saved["lastJobId"] = job["id"].clone();
                    if let Some(map) = saved.as_object_mut() {
                        map.remove("lastError");
                    }
                    let _ = state.store.put(crate::kinds::infrastructure::AUTOMATION, &saved);
                }
                state.store.audit("assistant.automation_dispatched", json!({
                    "id": id, "jobId": job_id, "scheduledFor": next_at,
                }));
                enqueued.push(job_id);
            }
            None => {
                let mut failed = claimed_with.unwrap_or(claimed);
                failed["lastError"] = json!("예약 작업을 대기열에 넣지 못했습니다.");
                let _ = state.store.put(crate::kinds::infrastructure::AUTOMATION, &failed);
                state.store.audit("assistant.automation_dispatch_failed", json!({"id": id}));
            }
        }
    }
    enqueued
}

pub fn start_scheduler(state: AppState) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(20));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tick.tick().await;
            if state.maintenance_mode() {
                continue;
            }
            let _ = dispatch_due(&state, Utc::now());
        }
    });
}

// ---------------------------------------------------------------------------
// Today summary + truthful status tool
// ---------------------------------------------------------------------------

pub fn today(state: &AppState) -> Value {
    let now = Utc::now();
    let now_text = format_utc(now);
    let soon = format_utc(now + ChronoDuration::hours(24));
    let upcoming: Vec<Value> = list_events(state, Some(&now_text), Some(&soon), None)
        .into_iter()
        .map(|record| public_event(&record))
        .take(8)
        .collect();
    let automations = list_automations(state);
    let enabled_automations: Vec<Value> = automations
        .iter()
        .filter(|record| record["enabled"].as_bool() == Some(true))
        .cloned()
        .collect();
    let emails = crate::engine::email::list_accounts(state);
    let sites = crate::engine::site_vault::list(state);
    let feeds = list_feeds(state);
    let mut next_automations = enabled_automations.clone();
    next_automations.sort_by(|left, right| {
        left["nextAt"].as_str().unwrap_or("").cmp(right["nextAt"].as_str().unwrap_or(""))
    });
    next_automations.truncate(5);
    json!({
        "now": now_text,
        "upcomingEvents": upcoming,
        "nextAutomations": next_automations,
        "counts": {
            "emails": emails.len(),
            "siteLogins": sites.len(),
            "calendarFeeds": feeds.len(),
            "automations": enabled_automations.len(),
        },
        "emails": emails.iter().map(|account| json!({
            "id": account["id"], "provider": account["provider"], "providerLabel": account["providerLabel"], "email": account["email"],
        })).collect::<Vec<_>>(),
        "siteLogins": sites.iter().map(|login| json!({
            "id": login["id"], "site": login["site"], "username": login["username"], "hasTotp": login["hasTotp"],
        })).collect::<Vec<_>>(),
    })
}

pub fn tool_assistant_status(state: &AppState) -> Value {
    let today = today(state);
    json!({
        "connections": today["counts"],
        "emails": today["emails"],
        "siteLogins": today["siteLogins"],
        "upcomingEvents": today["upcomingEvents"],
        "nextAutomations": today["nextAutomations"],
        "note": "비밀번호와 앱 비밀번호는 표시하지 않으며 저장 여부와 개수만 알려 줍니다.",
    })
}

pub fn tool_calendar_list(state: &AppState, args: &Value) -> Value {
    let limit = args["limit"].as_u64().unwrap_or(20).clamp(1, 50) as usize;
    let events = list_events(
        state,
        args["from"].as_str(),
        args["to"].as_str(),
        args["query"].as_str(),
    );
    let total = events.len();
    let events: Vec<Value> = events.into_iter().take(limit).map(|record| public_event(&record)).collect();
    json!({"count": events.len(), "total": total, "events": events})
}

pub fn tool_calendar_add(state: &AppState, args: &Value) -> Result<Value, String> {
    let saved = save_event(
        state,
        &json!({
            "title": args["title"],
            "startsAt": args["startsAt"],
            "endsAt": args["endsAt"],
            "location": args["location"],
            "notes": args["notes"],
            "allDay": args["allDay"],
        }),
    )?;
    Ok(json!({"ok": true, "event": saved}))
}

pub fn tool_calendar_remove(state: &AppState, args: &Value) -> Result<Value, String> {
    let id = args["id"].as_str().ok_or("삭제할 일정 ID가 필요합니다.")?;
    if !delete_event(state, id)? {
        return Err("일정을 찾을 수 없습니다.".into());
    }
    Ok(json!({"ok": true, "removed": id}))
}

pub fn tool_reminder_create(state: &AppState, args: &Value) -> Result<Value, String> {
    let saved = save_automation(
        state,
        &json!({
            "name": args["name"],
            "prompt": args["prompt"],
            "repeat": args["repeat"],
            "at": args["at"],
            "time": args["time"],
            "agentId": args["agentId"],
        }),
    )?;
    Ok(json!({"ok": true, "automation": saved}))
}

pub fn tool_reminder_list(state: &AppState) -> Value {
    json!({"automations": list_automations(state)})
}

pub fn tool_reminder_cancel(state: &AppState, args: &Value) -> Result<Value, String> {
    let id = args["id"].as_str().ok_or("취소할 예약 작업 ID가 필요합니다.")?;
    if !delete_automation(state, id)? {
        return Err("예약 작업을 찾을 수 없습니다.".into());
    }
    Ok(json!({"ok": true, "removed": id}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;

    fn temp_state(name: &str) -> (AppState, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "dominion-assistant-{}-{}",
            name,
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let config = Config {
            port: 0,
            data_dir: root.clone(),
            web_dir: root.join("web"),
            workspace: root.clone(),
        };
        let state = AppState::new(
            config.clone(),
            Store::open(&config.db_path()).unwrap(),
            Vault::open(&config.key_path()),
        );
        (state, root)
    }

    #[test]
    fn calendar_events_are_validated_filtered_and_sorted() {
        let (state, root) = temp_state("events");
        let earlier = save_event(
            &state,
            &json!({"title":"아침 회의","startsAt":"2026-12-30T09:00","location":"회의실"}),
        )
        .unwrap();
        let later = save_event(
            &state,
            &json!({"title":"점심 약속","startsAt":"2026-12-30T12:30","endsAt":"2026-12-30T13:30"}),
        )
        .unwrap();
        let all = list_events(&state, None, None, None);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0]["title"], "아침 회의");
        let found = list_events(&state, None, None, Some("점심"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["id"], later["id"]);
        assert!(save_event(&state, &json!({"title":"","startsAt":"2026-12-30T09:00"})).is_err());
        assert!(save_event(
            &state,
            &json!({"title":"역전","startsAt":"2026-12-30T10:00","endsAt":"2026-12-30T09:00"})
        )
        .is_err());
        assert!(delete_event(&state, earlier["id"].as_str().unwrap()).unwrap());
        assert_eq!(list_events(&state, None, None, None).len(), 1);
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn ics_parser_reads_events_and_feed_never_exposes_secret_url() {
        let ics = concat!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\n",
            "UID:meeting-1\r\nDTSTART;TZID=Asia/Seoul:20261230T090000\r\n",
            "DTEND;TZID=Asia/Seoul:20261230T100000\r\nSUMMARY:팀 회의\\, 주간\r\n",
            "LOCATION:본사\r\nDESCRIPTION:줄1\\n줄2\r\nEND:VEVENT\r\n",
            "BEGIN:VEVENT\r\nUID:all-day\r\nDTSTART;VALUE=DATE:20270101\r\n",
            "SUMMARY:신정 연휴\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        );
        let parsed = parse_ics(ics.as_bytes());
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].title, "팀 회의, 주간");
        assert_eq!(parsed[0].starts_at, "2026-12-30T00:00:00Z");
        assert_eq!(parsed[0].notes, "줄1\n줄2");
        assert!(parsed[1].all_day);

        let (state, root) = temp_state("feed-secret");
        let feed = save_feed(
            &state,
            &json!({"name":"내 캘린더","url":"https://calendar.example.com/secret-token.ics"}),
        )
        .unwrap();
        let stored = state.store.all(crate::kinds::personal::CALENDAR_FEED);
        for visible in [&feed, &json!(list_feeds(&state)), &json!(stored)] {
            let text = visible.to_string();
            assert!(!text.contains("secret-token"), "{text}");
        }
        assert!(save_feed(&state, &json!({"name":"로컬","url":"http://127.0.0.1/cal.ics"})).is_err());
        assert!(save_feed(&state, &json!({"name":"사설","url":"http://10.0.0.2/cal.ics"})).is_err());
        assert!(delete_feed(&state, feed["id"].as_str().unwrap()).unwrap());
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn automation_saves_next_run_and_due_dispatch_is_idempotent() {
        let (state, root) = temp_state("automation");
        let saved = save_automation(
            &state,
            &json!({
                "name":"아침 브리핑",
                "prompt":"오늘 일정과 새 메일을 요약해줘",
                "repeat":"daily",
                "time":"08:00"
            }),
        )
        .unwrap();
        assert_eq!(saved["repeat"], "daily");
        assert!(saved["nextAt"].as_str().is_some_and(|value| value.ends_with('Z')));
        assert!(save_automation(
            &state,
            &json!({"name":"나쁜 반복","prompt":"x","repeat":"hourly"})
        )
        .is_err());
        assert!(save_automation(
            &state,
            &json!({"name":"한 번","prompt":"x","repeat":"once"})
        )
        .is_err());
        let id = saved["id"].as_str().unwrap();
        assert!(save_automation(
            &state,
            &json!({"id": id, "name":"아침 브리핑", "enabled": true})
        )
        .is_ok());
        let record = state.store.get(crate::kinds::infrastructure::AUTOMATION, id).unwrap();
        let due_at = Utc::now() - ChronoDuration::seconds(5);
        let mut record = record;
        record["nextAt"] = json!(format_utc(due_at));
        record["enabled"] = json!(true);
        state.store.put(crate::kinds::infrastructure::AUTOMATION, &record).unwrap();
        let dispatched = dispatch_due(&state, Utc::now());
        assert_eq!(dispatched.len(), 1);
        let jobs = state.store.all(crate::kinds::job::JOB);
        assert_eq!(jobs.len(), 1);
        assert!(jobs[0]["input"]["prompt"].as_str().unwrap().contains("[예약 작업: 아침 브리핑]"));
        assert!(dispatch_due(&state, Utc::now()).is_empty(), "same occurrence is never dispatched twice");
        let updated = state.store.get(crate::kinds::infrastructure::AUTOMATION, id).unwrap();
        assert!(parse_local_timestamp(updated["nextAt"].as_str().unwrap()).unwrap() > Utc::now());
        assert_eq!(updated["runCount"], 1);
        let removed = delete_automation(&state, id).unwrap();
        assert!(removed);
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn today_summary_and_status_never_include_secrets() {
        let (state, root) = temp_state("today");
        save_event(
            &state,
            &json!({"title":"치과","startsAt":(Utc::now()+ChronoDuration::hours(1)).to_rfc3339(),"notes":"보험 카드"}),
        )
        .unwrap();
        crate::engine::site_vault::save(
            &state,
            &json!({"site":"bank.example","username":"owner","password":"TOP-SECRET-VAULT-PW"}),
        )
        .unwrap();
        crate::engine::email::save_account(
            &state,
            &json!({"provider":"gmail","email":"owner@gmail.com","password":"APP-PASSWORD-SECRET"}),
        )
        .unwrap();
        save_automation(
            &state,
            &json!({"name":"저녁 정리","prompt":"오늘 정리","repeat":"daily","time":"20:00"}),
        )
        .unwrap();
        let today_value = today(&state);
        let status_text = tool_assistant_status(&state).to_string();
        for text in [today_value.to_string(), status_text] {
            assert!(!text.contains("TOP-SECRET-VAULT-PW"), "{text}");
            assert!(!text.contains("APP-PASSWORD-SECRET"), "{text}");
        }
        let summary = today(&state);
        assert_eq!(summary["counts"]["emails"], 1);
        assert_eq!(summary["counts"]["siteLogins"], 1);
        assert_eq!(summary["counts"]["automations"], 1);
        assert_eq!(summary["upcomingEvents"].as_array().unwrap().len(), 1);
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }
}
