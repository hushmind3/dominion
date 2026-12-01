import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync,existsSync} from 'node:fs';
const read=p=>readFileSync(new URL('../'+p,import.meta.url),'utf8');
const exists=p=>existsSync(new URL('../'+p,import.meta.url));
test('portable Rust runtime owns only authority contracts and host admission',()=>{
 const manifest=read('crates/dominion-agent-runtime/Cargo.toml');
 assert.doesNotMatch(manifest,/dominion-agent-sdk|dominion-agent-algorithms|rusqlite|reqwest/);
 const src=read('crates/dominion-agent-runtime/src/lib.rs');
 for(const needle of ['pub struct Action','pub struct ToolSpec','pub struct Receipt','pub mod schema'])assert.ok(src.includes(needle),needle);
 assert.doesNotMatch(src,/BudgetLedger|ModelTokenBudget|pub mod scheduler|pub mod dispatch/);
 assert.doesNotMatch(src,/crate::state|crate::db/);
 assert.doesNotMatch(src,/pub mod drive|dispatch_model_turn/);
 assert.equal(exists('crates/dominion-agent-runtime/src/drive.rs'),false);
});
test('Pi SDK is the sole executable model/agent loop',()=>{
 assert.equal(exists('crates/dominion-agent-algorithms'),false);
 assert.equal(exists('crates/dominion-agent-sdk/src/native.rs'),false);
 for(const path of ['src/conversation/chat/runtime/turn.rs','src/conversation/chat/runtime/plain.rs',
    'src/conversation/chat/runtime/program.rs','src/conversation/chat/runtime/dispatch.rs',
    'src/conversation/chat/kernel_bridge.rs'])assert.equal(exists(path),false,path);
 const native=read('src/host/execution/native_agent.rs');
 const active=read('src/host/execution/pi_agent.rs');
 const chat=read('src/conversation/chat/runtime.rs');
 const bridge=read('pi-bridge/runner.mjs');
 assert.match(native,/super::pi_agent/);
 assert.match(active,/pub async fn run_with_sink/);
 assert.match(active,/authorized_tool\(/);
 assert.match(active,/nativePiStats/);
 assert.match(chat,/pi_chat::run\(/);
 assert.match(bridge,/Harness\.open/);
 assert.match(bridge,/openNodeSqliteStorage/);
 assert.match(bridge,/root\.submit/);
 assert.match(bridge,/submission\.wait/);
 assert.doesNotMatch(bridge,/createAgentSession|SessionManager\.continueRecent/);
 assert.match(bridge,/tool_call/);
 assert.doesNotMatch(bridge,/ReActLoop/);
});
test('portable replay remains read-only; host owns effects',()=>{
 const sdk=read('crates/dominion-agent-sdk/src/lib.rs');
 assert.match(sdk,/pub mod replay/);
 assert.doesNotMatch(sdk,/ReActLoop|StandardAlgorithm|FocusedAlgorithm|pub mod native/);
 const replay=read('crates/dominion-agent-sdk/src/replay.rs');
 assert.match(replay,/pub fn trace/);
 assert.doesNotMatch(replay,/std::process::Command|tokio::process::Command/);
 assert.equal(exists('crates/dominion-agent-runtime/src/dispatch.rs'),false);
 assert.equal(exists('crates/dominion-agent-runtime/src/scheduler.rs'),false);
});
