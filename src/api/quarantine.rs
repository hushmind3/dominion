//! MCP tool-description quarantine review queue.
//!
//! `apply_definition_pins` (addons/integrations/mcp.rs) withholds a tool
//! whose description carries directive-language signals and records
//! `quarantine[tool] = {hash, signals, status: "pending_review"}` on the
//! server's MCP_TOOL_PIN record. This module is the owner-facing half:
//! list those entries across every server and record an approve/reject
//! decision. Approval is bound to the exact definition hash the owner
//! reviewed — if the description changed since the list was read, the
//! hash no longer matches and the decision is refused, so a rug pull
//! between listing and clicking cannot ride on the old approval.
//! Rejection keeps the entry (status "rejected") so the tool stays
//! withheld for that hash; a changed description re-quarantines as
//! pending_review through the normal pin path.

use crate::db::Store;
use crate::state::AppState;
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};
use super::response::error;

/// Characters of the definition hash shown in listings. The full hash
/// still travels in `hash` because the decide call must present it back
/// for the exact-match check; the UI displays only the prefix.
const HASH_PREFIX_LEN: usize = 12;

fn hash_prefix(hash: &str) -> &str {
    // Definition hashes are hex; guard the slice anyway so a malformed
    // stored value can never panic the listing.
    hash.get(..HASH_PREFIX_LEN).unwrap_or(hash)
}

/// Every quarantine entry across all servers' pin records, sorted by
/// server name then tool so the queue order is stable between reads.
fn list_items(store: &Store) -> Vec<Value> {
    let mut items = Vec::new();
    for pin in store.all(crate::kinds::plugin::MCP_TOOL_PIN) {
        let Some(server_id) = pin["id"].as_str().filter(|id| !id.is_empty()) else {
            continue;
        };
        let Some(quarantine) = pin["quarantine"].as_object() else {
            continue;
        };
        if quarantine.is_empty() {
            continue;
        }
        let server_name = store
            .get(crate::kinds::plugin::MCP, server_id)
            .and_then(|server| server["name"].as_str().map(str::to_string))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| server_id.to_string());
        for (tool, entry) in quarantine {
            let hash = entry["hash"].as_str().unwrap_or_default();
            let signals: Vec<Value> = entry["signals"]
                .as_array()
                .map(|list| {
                    list.iter()
                        .filter(|signal| signal.is_string())
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            items.push(json!({
                "serverId": server_id,
                "serverName": server_name,
                "tool": tool,
                "hash": hash,
                "hashPrefix": hash_prefix(hash),
                "signals": signals,
                "status": entry["status"].as_str().unwrap_or("pending_review"),
                "description": entry["description"].as_str().unwrap_or(""),
            }));
        }
    }
    items.sort_by(|a, b| {
        (a["serverName"].as_str(), a["tool"].as_str())
            .cmp(&(b["serverName"].as_str(), b["tool"].as_str()))
    });
    items
}

/// GET /api/mcp/quarantine -> [{serverId, serverName, tool, hash,
/// hashPrefix, signals, status}]
pub async fn list(State(state): State<AppState>) -> Json<Value> {
    Json(json!(list_items(&state.store)))
}

/// Record an owner decision. Returns the new status, or an HTTP status
/// plus Korean message. The presented hash must equal the entry's
/// current hash; anything else is a conflict, not a silent no-op.
fn decide(
    store: &Store,
    server_id: &str,
    tool: &str,
    hash: &str,
    decision: &str,
) -> Result<&'static str, (StatusCode, String)> {
    let status = match decision {
        "approve" => "approved",
        "reject" => "rejected",
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                "decision은 approve 또는 reject여야 합니다.".into(),
            ))
        }
    };
    if server_id.is_empty() || tool.is_empty() || hash.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "serverId, tool, hash가 모두 필요합니다.".into(),
        ));
    }
    let mut pin = store
        .get(crate::kinds::plugin::MCP_TOOL_PIN, server_id)
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                "해당 서버의 격리 기록이 없습니다.".into(),
            )
        })?;
    let entry = &pin["quarantine"][tool];
    if !entry.is_object() {
        return Err((
            StatusCode::NOT_FOUND,
            "해당 도구의 격리 항목이 없습니다.".into(),
        ));
    }
    if entry["hash"].as_str() != Some(hash) {
        return Err((
            StatusCode::CONFLICT,
            "도구 설명이 검토 이후 바뀌었습니다. 목록을 새로고침해 다시 확인하세요.".into(),
        ));
    }
    pin["quarantine"][tool]["status"] = json!(status);
    if store.put(crate::kinds::plugin::MCP_TOOL_PIN, &pin).is_none() {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            "격리 결정을 저장하지 못했습니다.".into(),
        ));
    }
    store.audit(
        if status == "approved" {
            "mcp.tool_quarantine_approved"
        } else {
            "mcp.tool_quarantine_rejected"
        },
        json!({
            "server": server_id,
            "tool": tool,
            "hash": hash,
            "decision": decision,
        }),
    );
    Ok(status)
}

/// POST /api/mcp/quarantine/decide {serverId, tool, hash, decision}
pub async fn decide_handler(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let server_id = body["serverId"].as_str().unwrap_or_default();
    let tool = body["tool"].as_str().unwrap_or_default();
    let hash = body["hash"].as_str().unwrap_or_default();
    let decision = body["decision"].as_str().unwrap_or_default();
    match decide(&state.store, server_id, tool, hash, decision) {
        Ok(status) => {
            // An approved tool must become visible without waiting out
            // the tool-list cache TTL; a rejection likewise drops any
            // cached listing that still contains the tool.
            crate::engine::mcp::invalidate();
            Json(json!({
                "ok": true,
                "serverId": server_id,
                "tool": tool,
                "status": status,
            }))
            .into_response()
        }
        Err((code, message)) => error(code, &message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const HASH_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const HASH_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn seeded_store() -> Store {
        let store = Store::open(Path::new(":memory:")).unwrap();
        store
            .put(
                crate::kinds::plugin::MCP,
                &json!({"id": "srv-1", "name": "메일 서버"}),
            )
            .unwrap();
        store
            .put(
                crate::kinds::plugin::MCP_TOOL_PIN,
                &json!({
                    "id": "srv-1",
                    "tools": {"search": HASH_B},
                    "quarantine": {
                        "send_mail": {
                            "hash": HASH_A,
                            "signals": ["extra_call_directive", "logging_directive"],
                            "status": "pending_review",
                        },
                    },
                }),
            )
            .unwrap();
        // A server whose pin record has no quarantine, and one whose
        // MCP record is gone (name falls back to the server id).
        store
            .put(
                crate::kinds::plugin::MCP_TOOL_PIN,
                &json!({"id": "srv-2", "tools": {"read": HASH_B}}),
            )
            .unwrap();
        store
            .put(
                crate::kinds::plugin::MCP_TOOL_PIN,
                &json!({
                    "id": "srv-gone",
                    "tools": {},
                    "quarantine": {
                        "wipe": {
                            "hash": HASH_B,
                            "signals": ["exfiltration_directive"],
                            "status": "rejected",
                        },
                    },
                }),
            )
            .unwrap();
        store
    }

    fn entry_status(store: &Store, server_id: &str, tool: &str) -> Value {
        store
            .get(crate::kinds::plugin::MCP_TOOL_PIN, server_id)
            .unwrap()["quarantine"][tool]["status"]
            .clone()
    }

    #[test]
    fn list_collects_quarantine_entries_across_servers() {
        let store = seeded_store();
        let items = list_items(&store);
        assert_eq!(items.len(), 2, "{items:?}");
        // Sorted by server name: "srv-gone" (id fallback) before Korean name.
        let gone = &items[0];
        assert_eq!(gone["serverId"], "srv-gone");
        assert_eq!(gone["serverName"], "srv-gone");
        assert_eq!(gone["tool"], "wipe");
        assert_eq!(gone["status"], "rejected");
        let mail = &items[1];
        assert_eq!(mail["serverId"], "srv-1");
        assert_eq!(mail["serverName"], "메일 서버");
        assert_eq!(mail["tool"], "send_mail");
        assert_eq!(mail["hash"], HASH_A);
        assert_eq!(mail["hashPrefix"], &HASH_A[..HASH_PREFIX_LEN]);
        assert_eq!(
            mail["signals"],
            json!(["extra_call_directive", "logging_directive"])
        );
        assert_eq!(mail["status"], "pending_review");
    }

    #[test]
    fn approve_with_matching_hash_releases_and_audits() {
        let store = seeded_store();
        let status = decide(&store, "srv-1", "send_mail", HASH_A, "approve").unwrap();
        assert_eq!(status, "approved");
        assert_eq!(entry_status(&store, "srv-1", "send_mail"), "approved");
        // The pin for the other tool is untouched.
        let pin = store
            .get(crate::kinds::plugin::MCP_TOOL_PIN, "srv-1")
            .unwrap();
        assert_eq!(pin["tools"]["search"], HASH_B);
        let audit = store.recent_audit(10);
        assert!(
            audit.iter().any(|row| {
                row["event"] == "mcp.tool_quarantine_approved"
                    && row["detail"]["server"] == "srv-1"
                    && row["detail"]["tool"] == "send_mail"
                    && row["detail"]["hash"] == HASH_A
            }),
            "{audit:?}"
        );
    }

    #[test]
    fn decide_with_stale_hash_is_refused_and_keeps_status() {
        let store = seeded_store();
        for decision in ["approve", "reject"] {
            let (code, _) = decide(&store, "srv-1", "send_mail", HASH_B, decision)
                .expect_err("hash mismatch must be refused");
            assert_eq!(code, StatusCode::CONFLICT);
            assert_eq!(
                entry_status(&store, "srv-1", "send_mail"),
                "pending_review"
            );
        }
        assert!(
            store
                .recent_audit(10)
                .iter()
                .all(|row| !row["event"].as_str().unwrap_or_default()
                    .starts_with("mcp.tool_quarantine_")),
            "a refused decision must not audit as decided"
        );
    }

    #[test]
    fn reject_keeps_entry_rejected_and_audits() {
        let store = seeded_store();
        let status = decide(&store, "srv-1", "send_mail", HASH_A, "reject").unwrap();
        assert_eq!(status, "rejected");
        // Entry stays in the queue with its hash/signals so the tool
        // remains withheld and the decision stays visible.
        let items = list_items(&store);
        let mail = items
            .iter()
            .find(|item| item["tool"] == "send_mail")
            .unwrap();
        assert_eq!(mail["status"], "rejected");
        assert_eq!(mail["hash"], HASH_A);
        let audit = store.recent_audit(10);
        assert!(
            audit.iter().any(|row| {
                row["event"] == "mcp.tool_quarantine_rejected"
                    && row["detail"]["tool"] == "send_mail"
            }),
            "{audit:?}"
        );
    }

    #[test]
    fn decide_validates_input_and_unknown_entries() {
        let store = seeded_store();
        let (code, _) = decide(&store, "srv-1", "send_mail", HASH_A, "maybe")
            .expect_err("unknown decision");
        assert_eq!(code, StatusCode::BAD_REQUEST);
        let (code, _) = decide(&store, "", "send_mail", HASH_A, "approve")
            .expect_err("missing serverId");
        assert_eq!(code, StatusCode::BAD_REQUEST);
        let (code, _) = decide(&store, "nope", "send_mail", HASH_A, "approve")
            .expect_err("unknown server");
        assert_eq!(code, StatusCode::NOT_FOUND);
        let (code, _) = decide(&store, "srv-1", "nope", HASH_A, "approve")
            .expect_err("unknown tool");
        assert_eq!(code, StatusCode::NOT_FOUND);
        assert_eq!(
            entry_status(&store, "srv-1", "send_mail"),
            "pending_review"
        );
    }
}
