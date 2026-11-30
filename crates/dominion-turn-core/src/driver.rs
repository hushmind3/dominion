//! Intrinsic agent execution protocol, independent of providers and add-ons.
//! The host owns I/O, approval, tool implementations, context, planning and
//! history. Only this driver admits model rounds and provider-visible calls.
use serde_json::Value;
use std::future::Future;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Answer,
    Execute { calls: usize },
}

/// One turn-local monotonic state machine; no storage or transport ownership.
pub struct Driver {
    max_rounds: usize,
    max_tools: usize,
    rounds: usize,
    proposals: usize,
    seen_call_ids: HashSet<String>,
}

impl Driver {
    pub fn new(max_rounds: usize, max_tools: usize) -> Self {
        Self { max_rounds, max_tools, rounds: 0, proposals: 0, seen_call_ids: HashSet::new() }
    }

    /// Single run-loop scheduling gate for Chat and every SDK port. The
    /// host may request a clean stop after verified work; otherwise the
    /// driver is authoritative about cancellation and the next provider call.
    /// The next index is zero-based for host event/accounting compatibility.
    pub fn next_model_round(&self, finished:bool, cancelled:bool)
        -> Result<Option<usize>, &'static str> {
        if cancelled {return Err("execution cancelled");}
        if finished || self.rounds>=self.max_rounds {return Ok(None);}
        Ok(Some(self.rounds))
    }

    pub(crate) fn round_number(&self) -> usize {
        self.rounds
    }

    pub fn begin_model_round(&mut self, cancelled: bool) -> Result<(), &'static str> {
        if cancelled {return Err("execution cancelled");}
        if self.rounds >= self.max_rounds {return Err("model round limit exceeded");}
        self.rounds += 1;
        // Provider call IDs are scoped to one model response, not the whole
        // execution. A new response may legitimately reuse the same ID;
        // durable effect identity includes run, round and call index.
        self.seen_call_ids.clear();
        Ok(())
    }

    /// The core admits a model round before the supplied provider future is
    /// polled. Provider selection, streaming and fallback stay in services.
    pub async fn request_model<T, F>(&mut self, cancelled: bool, provider_call: F)
        -> Result<T, String>
    where F: Future<Output = Result<T, String>> {
        self.begin_model_round(cancelled).map_err(str::to_string)?;
        provider_call.await
    }

    pub fn select_step(&self, count: usize, tools_enabled: bool)
        -> Result<Step, &'static str> {
        if count == 0 {return Ok(Step::Answer);}
        if !tools_enabled {return Err("tool execution disabled");}
        if count > self.max_tools.saturating_mul(2).saturating_sub(self.proposals) {
            return Err("tool proposal limit exceeded");
        }
        Ok(Step::Execute { calls: count })
    }

    /// Compare against exactly what the provider was shown in the CURRENT
    /// model request. Hidden MCP names may not be guessed, including inside a
    /// parallel read group where only the first item was formerly checked.
    pub fn advertised(name: &str, visible: &[Value]) -> bool {
        !name.trim().is_empty() && visible.iter().any(|schema| {
            schema.pointer("/function/name")
                .or_else(||schema.get("name"))
                .and_then(Value::as_str)==Some(name)
        })
    }

    /// Pure provider-response identity validation, shared by the standalone
    /// loop and native Chat before persisting assistant/tool-call history.
    /// Missing IDs may be assigned once by the host; duplicate provided IDs
    /// are never silently rewritten into fresh tool authority.
    pub fn validate_call_ids<'a>(
        ids:impl IntoIterator<Item=&'a str>
    )->Result<(),&'static str>{
        let mut seen=HashSet::new();
        for id in ids{
            if id.trim().is_empty()||!seen.insert(id){
                return Err("duplicate or missing tool call id");
            }
        }
        Ok(())
    }

    /// Atomically reserve every tool call in one model response before any host
    /// side effect. Duplicate IDs within the same response or repeated batch
    /// admission are rejected; a later model round may reuse the provider ID.
    /// Durable effects must be keyed by run+round+index, not provider call ID.
    /// Names must be visible in the current model round.
    pub fn admit_batch<'a>(
        &mut self, calls: impl IntoIterator<Item = (&'a str, &'a str)>,
        visible: &[Value], enabled: bool,
    ) -> Result<(), &'static str> {
        if !enabled { return Err("tool execution disabled"); }
        let pending: Vec<_> = calls.into_iter().collect();
        if pending.len() > self.max_tools.saturating_mul(2).saturating_sub(self.proposals) {
            return Err("tool proposal limit exceeded");
        }
        Self::validate_call_ids(pending.iter().map(|(id,_)|*id))?;
        for (id, name) in &pending {
            if self.seen_call_ids.contains(*id){
                return Err("duplicate or missing tool call id");
            }
            if !Self::advertised(name, visible) {
                return Err("tool was not advertised");
            }
        }
        let count = pending.len();
        for (id, _) in pending { self.seen_call_ids.insert(id.to_owned()); }
        self.proposals += count;
        Ok(())
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shared_next_round_scheduler_prevents_both_host_loops_from_exceeding_limits(){
        let mut driver=Driver::new(2,4);
        assert_eq!(driver.next_model_round(false,false),Ok(Some(0)));
        assert_eq!(driver.next_model_round(true,false),Ok(None));
        assert_eq!(driver.next_model_round(true,true),Err("execution cancelled"));
        driver.begin_model_round(false).unwrap();
        assert_eq!(driver.next_model_round(false,false),Ok(Some(1)));
        driver.begin_model_round(false).unwrap();
        assert_eq!(driver.next_model_round(false,false),Ok(None));
        assert_eq!(driver.next_model_round(false,true),Err("execution cancelled"));
    }

    #[test]
    fn rounds_and_cancellation_are_monotonic() {
        let mut gate=Driver::new(2,3);
        assert_eq!(gate.begin_model_round(true),Err("execution cancelled"));
        assert!(gate.begin_model_round(false).is_ok());
        assert!(gate.begin_model_round(false).is_ok());
        assert_eq!(gate.begin_model_round(false),Err("model round limit exceeded"));
    }

    #[test]
    fn only_currently_advertised_tools_can_execute() {
        let visible=vec![json!({"type":"function","function":{
            "name":"mcp__safe__read","parameters":{"type":"object"}
        }})];
        let mut gate=Driver::new(3,2);
        assert_eq!(gate.select_step(0,false),Ok(Step::Answer));
        assert_eq!(gate.select_step(1,false),Err("tool execution disabled"));
        assert_eq!(gate.admit_batch([("id-a","mcp__safe__read")],&visible,false),
            Err("tool execution disabled"));
        assert_eq!(gate.admit_batch([("id-a","mcp__safe__delete")],&visible,true),
            Err("tool was not advertised"));
        assert!(gate.admit_batch([("id-a","mcp__safe__read")],&visible,true).is_ok());
        assert_eq!(gate.select_step(4,true),Err("tool proposal limit exceeded"));
        assert!(!Driver::advertised("mcp__safe__read_more",&visible));
    }

    #[test]
    fn reused_provider_id_in_a_later_round_keeps_distinct_effect_authority(){
        let visible=vec![json!({"name":"workspace_list"})];
        let mut gate=Driver::new(3,4);
        gate.begin_model_round(false).unwrap();
        assert!(gate.admit_batch([("reused","workspace_list")],&visible,true).is_ok());
        assert_eq!(gate.admit_batch([("reused","workspace_list")],&visible,true),
            Err("duplicate or missing tool call id"));
        gate.begin_model_round(false).unwrap();
        assert!(gate.admit_batch([("reused","workspace_list")],&visible,true).is_ok());
        // The cumulative tool budget must not reset with the provider's ID scope.
        assert_eq!(gate.select_step(9,true),Err("tool proposal limit exceeded"));
        assert_eq!(Driver::validate_call_ids(["reused","reused"]),
            Err("duplicate or missing tool call id"));
    }

    #[test]
    fn parallel_read_batch_never_bypasses_hidden_tool_authority() {
        let visible=vec![json!({"type":"function","function":{
            "name":"workspace_read","parameters":{"type":"object"}
        }})];
        let mut gate=Driver::new(3,3);
        assert_eq!(gate.admit_batch([
            ("r1","workspace_read"),("r2","mcp__other__read")
        ],&visible,true),Err("tool was not advertised"));
        // A rejected batch cannot reserve an earlier valid sibling.
        assert!(gate.admit_batch([
            ("r1","workspace_read"),("r2","workspace_read")
        ],&visible,true).is_ok());
        assert_eq!(gate.admit_batch([
            ("r3","workspace_read"),("r4","file_read")
        ],&visible,true),Err("tool was not advertised"));
    }

    #[tokio::test]
    async fn cancelled_round_never_polls_its_provider() {
        use std::cell::Cell;
        let called=Cell::new(false);
        let mut driver=Driver::new(1,1);
        let future=async {called.set(true); Ok::<_,String>("response")};
        assert_eq!(driver.request_model(true,future).await,
            Err("execution cancelled".to_string()));
        assert!(!called.get());
        let result=driver.request_model(false,async {Ok::<_,String>("ok")}).await;
        assert_eq!(result,Ok("ok"));
        assert_eq!(driver.request_model(false,async {Ok::<_,String>("no")}).await,
            Err("model round limit exceeded".to_string()));
    }

    #[test]
    fn shared_response_identity_rejects_duplicate_provider_calls_before_persistence(){
        assert!(Driver::validate_call_ids(["a","b"]).is_ok());
        assert_eq!(Driver::validate_call_ids(["a","a"]),
            Err("duplicate or missing tool call id"));
        assert_eq!(Driver::validate_call_ids(["a","  "]),
            Err("duplicate or missing tool call id"));
    }

    #[test]
    fn tool_proposal_budget_has_no_wraparound() {
        let mut gate=Driver::new(2,1);
        let visible=vec![json!({"name":"workspace_read"})];
        assert!(gate.admit_batch([
            ("c1","workspace_read"),("c2","workspace_read")
        ],&visible,true).is_ok());
        assert_eq!(gate.admit_batch([
            ("c3","workspace_read")
        ],&visible,true),Err("tool proposal limit exceeded"));
    }
    #[test]
    fn atomic_batch_rejects_hidden_duplicate_and_over_budget_calls_without_reserving_any() {
        let visible=vec![json!({"name":"file_read"})];
        let mut gate=Driver::new(3,2);
        assert_eq!(gate.admit_batch([("x","file_read"),("x","file_read")],
            &visible,true),Err("duplicate or missing tool call id"));
        assert_eq!(gate.admit_batch([("x","file_read"),("y","mcp__hidden")],
            &visible,true),Err("tool was not advertised"));
        assert!(gate.admit_batch([("x","file_read"),("y","file_read")],
            &visible,true).is_ok());
        assert_eq!(gate.admit_batch([("x","file_read")],
            &visible,true),Err("duplicate or missing tool call id"));
        assert_eq!(gate.admit_batch([("z","file_read"),("w","file_read"),
            ("v","file_read")],&visible,true),Err("tool proposal limit exceeded"));
        assert!(gate.admit_batch([("z","file_read"),("w","file_read")],
            &visible,true).is_ok());
    }

}
