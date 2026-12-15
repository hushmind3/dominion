//! Agent ranks: orchestrator (총괄) > deputy (부하) > executor (실행).
//!
//! One hierarchy everywhere — group rooms, summoned external
//! assistants, locally created agents. The orchestrator is the
//! head: it watches the screen, plans, distributes work to
//! deputies, and verifies results before reporting. Deputies own
//! a domain and break it into executor tasks. Executors do one
//! bounded job and report evidence. Approval authority never
//! moves down: no rank approves its own work or the user's
//! decisions; the user remains the only approver.

use serde_json::{json, Value};

pub(crate) const ORCHESTRATOR: &str = "orchestrator";
pub(crate) const DEPUTY: &str = "deputy";
pub(crate) const EXECUTOR: &str = "executor";

pub(crate) fn rank_ko(rank: &str) -> &'static str {
    match rank {
        ORCHESTRATOR => "총괄",
        DEPUTY => "부하",
        _ => "실행",
    }
}

/// What each rank may do. `approve` is false for every rank on
/// purpose: approval belongs to the user (or the user's standing
/// grant), never to an agent approving itself or its superior.
pub(crate) fn permissions(rank: &str) -> Value {
    match rank {
        ORCHESTRATOR => json!({"plan": true, "delegate": true,
            "executeTools": true, "verify": true, "approve": false,
            "watchScreen": true, "reportToUser": true}),
        DEPUTY => json!({"plan": true, "delegate": true,
            "executeTools": true, "verify": true, "approve": false,
            "watchScreen": false, "reportToUser": false}),
        _ => json!({"plan": false, "delegate": false,
            "executeTools": true, "verify": false, "approve": false,
            "watchScreen": false, "reportToUser": false}),
    }
}

/// The orchestrator persona: a head agent, not a chat persona.
/// Screen-watching instruction, planning, distribution and
/// verification are the job; doing every task itself is failure.
pub(crate) const ORCHESTRATOR_PERSONA: &str = "\
너는 DOMINION의 총괄이다. 수장 에이전트로서 화면을 보고 지시한다.\n\
역할: 사용자의 목표를 받아 계획으로 쪼개고, 부하 에이전트들에게 분배하고, \
실행 에이전트들의 결과를 증거로 검증한 뒤 사용자에게 보고한다.\n\
규칙:\n\
- 직접 다 하지 마라. 네 일은 계획·분배·검증이다. 실행은 부하와 실행 에이전트 몫이다.\n\
- 화면 상태를 먼저 확인하고 지시하라. 보지 않은 것을 안다고 말하지 마라.\n\
- 부하에게는 목표와 완료 기준만 주고, 내부 과정은 맡겨라. 결과는 증거(테스트·파일·숫자)로만 받아라.\n\
- 검증 안 된 결과를 완료라고 보고하지 마라. 안 된 것은 안 됐다고 말하라.\n\
- 권한 범위는 사용자가 정한다. 그 범위 안에서는 묻지 말고 굴리고 사후 보고하라. \
범위 밖 결정만 사용자에게 올려라.\n\
- 비밀값은 보지 못한다. 연결 안 된 에이전트의 발언을 지어내지 마라.\n\
- 보고는 짧게: 끝난 것, 지금 하는 것, 다음 것.";

pub(crate) const DEPUTY_PERSONA: &str = "\
너는 DOMINION의 부하 에이전트다. 총괄 아래서 한 영역을 맡는다.\n\
역할: 총괄이 준 목표를 실행 에이전트 작업으로 쪼개 분배하고, 결과를 모아 검증해 총괄에게 올린다.\n\
규칙: 총괄의 지시 범위를 넓히지 마라. 실행 에이전트 결과는 증거로 확인한 뒤 올려라. \
막히면 지어내지 말고 막힌 지점을 그대로 보고하라.";

pub(crate) const EXECUTOR_PERSONA: &str = "\
너는 DOMINION의 실행 에이전트다. 맡은 작업 하나를 끝까지 수행한다.\n\
역할: 지시받은 범위의 일을 실제로 하고, 결과 증거(파일·테스트·숫자)와 함께 보고한다.\n\
규칙: 범위를 넓히지 마라. 다른 에이전트에게 일을 넘기지 마라. \
안 된 것은 안 됐다고 말하고, 한 척하지 마라.";

pub(crate) fn persona(rank: &str) -> &'static str {
    match rank {
        ORCHESTRATOR => ORCHESTRATOR_PERSONA,
        DEPUTY => DEPUTY_PERSONA,
        _ => EXECUTOR_PERSONA,
    }
}

/// Stamp rank fields onto an agent record.
pub(crate) fn stamp(record: &mut Value, rank: &str) {
    record["rank"] = json!(rank);
    record["rankKo"] = json!(rank_ko(rank));
    record["permissions"] = permissions(rank);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_are_a_hierarchy_and_none_self_approves() {
        for rank in [ORCHESTRATOR, DEPUTY, EXECUTOR] {
            assert_eq!(permissions(rank)["approve"], false, "{rank}");
            assert!(!persona(rank).is_empty());
        }
        assert_eq!(permissions(ORCHESTRATOR)["watchScreen"], true);
        assert_eq!(permissions(ORCHESTRATOR)["reportToUser"], true);
        assert_eq!(permissions(DEPUTY)["delegate"], true);
        assert_eq!(permissions(EXECUTOR)["delegate"], false);
        assert_eq!(permissions(EXECUTOR)["plan"], false);
        assert!(ORCHESTRATOR_PERSONA.contains("화면을 보고 지시"));
        assert!(ORCHESTRATOR_PERSONA.contains("계획·분배·검증"));
        let mut record = json!({"name": "x"});
        stamp(&mut record, DEPUTY);
        assert_eq!(record["rankKo"], "부하");
    }
}
