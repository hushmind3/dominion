//! Operator-curated built-in skills (blueprint §2.13): the operator
//! ships a small set inside the binary and replaces them on update.
//! The user never installs or edits these to make the product work;
//! they may disable one, and a user edit is never overwritten.
use crate::state::AppState;
use serde_json::{json, Value};

pub const OPERATOR_SKILL_VERSION: u64 = 1;

struct Builtin {
    slug: &'static str,
    name: &'static str,
    description: &'static str,
    instructions: &'static str,
}

const BUILTINS: &[Builtin] = &[
    Builtin {
        slug: "verified-web-research",
        name: "검증된 웹 조사",
        description: "최신 정보는 검색 결과로 확인하고 출처를 남긴다",
        instructions: "---\nname: 검증된 웹 조사\ndescription: 최신 정보는 검색 결과로 확인하고 출처를 남긴다\ndominion:\n  requires:\n    tools: [web_search, http_fetch]\n    bins: []\n    env: []\n    platforms: [macos, linux, windows]\n  permissions:\n    network: true\n    shell: false\n    filesystem: read\n  forbids:\n    tools: []\n  provenance:\n    source: dominion-operator\n    version: 1.0.0\n---\n최신 정보, 가격, 일정, 버전처럼 바뀔 수 있는 사실은 기억으로 답하지 말고 web_search로 확인한다. 검색 결과가 부족하면 http_fetch로 원문을 읽는다. 답변에는 확인한 출처를 남기고, 확인하지 못한 것은 확인하지 못했다고 말한다. 검색했다고 주장만 하고 결과를 확보하지 못한 답변은 만들지 않는다.\n",
    },
    Builtin {
        slug: "safe-file-work",
        name: "안전한 파일 작업",
        description: "지우거나 덮어쓰기 전에 읽고, 바꾼 뒤 검증한다",
        instructions: "---\nname: 안전한 파일 작업\ndescription: 지우거나 덮어쓰기 전에 읽고, 바꾼 뒤 검증한다\ndominion:\n  requires:\n    tools: [workspace_read, workspace_write]\n    bins: []\n    env: []\n    platforms: [macos, linux, windows]\n  permissions:\n    network: false\n    shell: false\n    filesystem: write\n  forbids:\n    tools: []\n  provenance:\n    source: dominion-operator\n    version: 1.0.0\n---\n파일을 바꾸기 전에 현재 내용을 읽는다. 삭제는 되돌릴 수 없으므로 대상을 확인하고, 가능하면 지우지 말고 옮긴다. 바꾼 뒤에는 다시 읽어 의도한 내용이 들어갔는지 검증하고, 검증 결과를 근거로 완료를 말한다.\n",
    },
    Builtin {
        slug: "group-discussion",
        name: "그룹 토론 진행",
        description: "독립 답안 뒤 반박 한 라운드, 총괄이 종료한다",
        instructions: "---\nname: 그룹 토론 진행\ndescription: 독립 답안 뒤 반박 한 라운드, 총괄이 종료한다\ndominion:\n  requires:\n    tools: []\n    bins: []\n    env: []\n    platforms: [macos, linux, windows]\n  permissions:\n    network: false\n    shell: false\n    filesystem: read\n  forbids:\n    tools: []\n  provenance:\n    source: dominion-operator\n    version: 1.0.0\n---\n그룹방에서는 각자 독립적으로 먼저 답하고, 그다음 서로의 답에 반박을 한 라운드만 한다. 같은 모델 복제끼리 토론을 길게 끌지 않는다. 총괄이 합의와 이견을 정리해 종료하고, 예산을 넘기면 결론을 낸다.\n",
    },
];

fn record_for(builtin: &Builtin, enabled: bool) -> Value {
    let mut record = json!({
        "id": format!("builtin:{}", builtin.slug),
        "name": builtin.name,
        "description": builtin.description,
        "instructions": builtin.instructions,
        "enabled": enabled,
        "status": if enabled { "active" } else { "draft" },
        "source": "operator", "scope": "global", "shareWithRooms": true,
        "operatorVersion": OPERATOR_SKILL_VERSION,
        "operatorHash": crate::engine::skill_manifest::content_sha256(builtin.instructions),
    });
    crate::engine::skill_manifest::stamp(&mut record);
    record
}

/// Seed or refresh operator skills. Idempotent: an unchanged record
/// is left alone, an older operator version is replaced in place
/// (same id, user's enable choice preserved), and a record the user
/// edited (body no longer matches the operator hash) is never
/// overwritten.
pub fn seed_operator_skills(state: &AppState) -> usize {
    let mut changed = 0;
    for builtin in BUILTINS {
        let id = format!("builtin:{}", builtin.slug);
        let existing = state.store.get(crate::kinds::agent::SKILL, &id);
        match existing {
            None => {
                if let Some(saved) =
                    state.store.put(crate::kinds::agent::SKILL, &record_for(builtin, true))
                {
                    state.bus.record(crate::kinds::agent::SKILL, &saved);
                    changed += 1;
                }
            }
            Some(record) => {
                let body = record["instructions"].as_str().unwrap_or("");
                let user_edited = record["operatorHash"].as_str().is_some_and(|hash| {
                    crate::engine::skill_manifest::content_sha256(body) != hash
                });
                if user_edited {
                    continue;
                }
                let version = record["operatorVersion"].as_u64().unwrap_or(0);
                if version < OPERATOR_SKILL_VERSION
                    || body != builtin.instructions
                {
                    let enabled = record["enabled"] == true;
                    if let Some(saved) = state
                        .store
                        .put(crate::kinds::agent::SKILL, &record_for(builtin, enabled))
                    {
                        state.bus.record(crate::kinds::agent::SKILL, &saved);
                        changed += 1;
                    }
                }
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> AppState {
        let dir = std::env::temp_dir().join(format!(
            "dominion-operator-skills-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir,
        };
        AppState::new(
            config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()),
        )
    }

    #[test]
    fn operator_skills_seed_once_and_preserve_user_choices() {
        let state = state();
        assert_eq!(seed_operator_skills(&state), BUILTINS.len());
        assert_eq!(seed_operator_skills(&state), 0, "seed must be idempotent");
        for builtin in BUILTINS {
            let record = state
                .store
                .get(crate::kinds::agent::SKILL, &format!("builtin:{}", builtin.slug))
                .unwrap();
            assert_eq!(record["enabled"], true);
            assert_eq!(record["source"], "operator");
            assert!(
                crate::engine::skill_manifest::record_blockers(&record, true).is_empty(),
                "{} must pass the activation gate: {:?}",
                builtin.slug,
                crate::engine::skill_manifest::record_blockers(&record, true)
            );
        }
        // User disables one and edits another: refresh keeps both.
        let mut disabled = state
            .store
            .get(crate::kinds::agent::SKILL, "builtin:safe-file-work")
            .unwrap();
        disabled["enabled"] = json!(false);
        disabled["operatorVersion"] = json!(0);
        state.store.put(crate::kinds::agent::SKILL, &disabled);
        let mut edited = state
            .store
            .get(crate::kinds::agent::SKILL, "builtin:group-discussion")
            .unwrap();
        edited["instructions"] = json!("사용자가 고친 본문");
        edited["operatorVersion"] = json!(0);
        state.store.put(crate::kinds::agent::SKILL, &edited);

        seed_operator_skills(&state);
        let disabled = state
            .store
            .get(crate::kinds::agent::SKILL, "builtin:safe-file-work")
            .unwrap();
        assert_eq!(disabled["enabled"], false, "enable choice preserved");
        assert_eq!(disabled["operatorVersion"], OPERATOR_SKILL_VERSION);
        let edited = state
            .store
            .get(crate::kinds::agent::SKILL, "builtin:group-discussion")
            .unwrap();
        assert_eq!(edited["instructions"], "사용자가 고친 본문");
        let _ = std::fs::remove_dir_all(state.config.data_dir.clone());
    }
}
