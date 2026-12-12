// Inspect the native runtime graph and existing delivery contracts.
import {execFileSync} from 'node:child_process'
import {existsSync,readdirSync,readFileSync} from 'node:fs'
import path from 'node:path'
import {fileURLToPath} from 'node:url'
const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..')
const meta=JSON.parse(execFileSync('cargo',['metadata','--format-version','1','--no-deps','--locked'],{cwd:root,encoding:'utf8'}))
const members=meta.packages.filter(pkg=>meta.workspace_members.includes(pkg.id))
const product=members.find(pkg=>pkg.name==='dominion')
const core=members.find(pkg=>pkg.name==='dominion-core')
const algorithms=members.find(pkg=>pkg.name==='dominion-algorithms')
const sdk=members.find(pkg=>pkg.name==='dominion-agent-sdk')
const harness=members.find(pkg=>pkg.name==='dominion-harness')
if(!product||!core||!algorithms||!sdk||!harness)throw Error('Missing product/native core/algorithm/SDK workspace member')
const dependsOn=(from,to)=>from.dependencies.some(dep=>dep.name===to.name&&dep.path===path.dirname(to.manifest_path))
if(!dependsOn(product,sdk)||!dependsOn(sdk,core)||!dependsOn(sdk,algorithms)||
   !dependsOn(sdk,harness)||!dependsOn(harness,core)||harness.dependencies.some(dep=>[sdk.name,product.name,algorithms.name].includes(dep.name))||core.dependencies.some(dep=>dep.name===harness.name)||
   core.dependencies.some(dep=>dep.name===sdk.name)||algorithms.dependencies.some(dep=>dep.name===sdk.name)||
   sdk.dependencies.some(dep=>dep.name===product.name))
  throw Error('Native SDK must compose core and algorithms independently of the product')
const sdkLib=readFileSync(path.join(root,'crates/dominion-agent-sdk/src/lib.rs'),'utf8')
if(!sdkLib.includes('AgentLoop::run(&Engine, host, context)'))
  throw Error('Native SDK must delegate to the one existing execution loop')
for(const pkg of members)if(!existsSync(pkg.manifest_path))throw Error('Missing manifest: '+pkg.manifest_path)
if(!product.dependencies.some(dep=>dep.name===core.name&&dep.path===path.dirname(core.manifest_path))||
   !product.dependencies.some(dep=>dep.name===algorithms.name&&dep.path===path.dirname(algorithms.manifest_path)))
  throw Error('Product gateway must compose core and algorithms')
if(!algorithms.dependencies.some(dep=>dep.name===core.name&&dep.path===path.dirname(core.manifest_path))||
   core.dependencies.some(dep=>dep.name===algorithms.name))
  throw Error('Algorithm dependency must point towards core, never backwards')
// Keep real-process E2E contracts focused while preventing a silent loss
// of the original cases during test refactors.
const e2eModules=['room_identity','room_collaboration','run_recovery',
  'experiments_backup','adaptation_program','preflight_tools','http_execution',
  'procedure_collaboration','codex_and_sdk']
const e2eRoot=readFileSync(path.join(root,'tests/e2e.rs'),'utf8')
if(e2eRoot.split('\n').length>1000)throw Error('E2E shared harness has grown too large')
let e2eCases=0
for(const name of e2eModules){
  const file='tests/e2e/'+name+'.rs'
  if(!e2eRoot.includes('mod '+name+';'))throw Error('E2E module missing from root: '+name)
  const body=readFileSync(path.join(root,file),'utf8')
  const lines=body.split('\n').length
  if(lines>1500)throw Error('E2E module grew past 1500 lines: '+file+' ('+lines+')')
  e2eCases+=(body.match(/^#\[test\]/gm)||[]).length
}
// Baseline grows only when a deliberately reviewed real-process case is
// added. Do not silently drop old tests while claiming full E2E coverage.
const expectedE2eCases=128
if(e2eCases!==expectedE2eCases)throw Error('E2E regression tests lost or duplicated: '+e2eCases+' (expected '+expectedE2eCases+')')

const runtime=readFileSync(path.join(root,'src/engine/chat/runtime.rs'),'utf8')
// Product-specific chat phases must be owned outside the native chat directory.
// This keeps the native execution loop small without changing its module API.
const chatModule=readFileSync(path.join(root,'src/engine/chat/mod.rs'),'utf8')
for(const [owner,original,replacement] of [["src/engine/chat/runtime.rs","src/engine/chat/product.rs","src/addons/integrations/chat_product.rs"],["src/engine/chat/mod.rs","src/engine/chat/context.rs","src/addons/knowledge/chat_context.rs"],["src/engine/chat/mod.rs","src/engine/chat/room_context.rs","src/addons/integrations/chat_room_context.rs"],["src/engine/chat/runtime.rs","src/engine/chat/runtime/program.rs","src/addons/strategies/chat_program.rs"],["src/engine/chat/runtime.rs","src/engine/chat/runtime/adaptation.rs","src/addons/strategies/chat_adaptation.rs"]]){
  const declared=owner==='src/engine/chat/mod.rs'?chatModule:
    readFileSync(path.join(root,owner),'utf8')
  if(!declared.includes('../../'+replacement.replace(/^src\//,''))||
     existsSync(path.join(root,original))||
     !existsSync(path.join(root,replacement)))
    throw Error('Chat product extension leaked into engine: '+original)
}
const boardAddonIndex=readFileSync(path.join(root,'src/addons/mod.rs'),'utf8')
const externalBridge=readFileSync(path.join(root,'src/addons/integrations/agent_bridge.rs'),'utf8')
if(!externalBridge.includes('pub async fn inspect(')||
   !externalBridge.includes('session["delegationProfile"]!="inspection"')||
   !readFileSync(path.join(root,'src/addons/integrations/tool_delegation.rs'),'utf8').includes('"externalRuntime":external'))
  throw Error('External agent bridge lost its isolated inspection boundary')
const teamOrchestrator=readFileSync(path.join(root,'src/addons/operations/team_orchestrator.rs'),'utf8')
const nativeTools=readFileSync(path.join(root,'src/engine/tools.rs'),'utf8')
if(!teamOrchestrator.includes('pub async fn start(')||
   !teamOrchestrator.includes('pub async fn run(')||
   !teamOrchestrator.includes('pub async fn integrate(')||
   !/"team_execute"\s*=>\s*\{[^}]*crate::addons::team_orchestrator::start\(/.test(nativeTools)||
   !nativeTools.includes('"team_integrate" => crate::addons::team_orchestrator::integrate('))
  throw Error('Native Lead team runner lost its tool admission, coordinator or approval path')
const taskDag=readFileSync(path.join(root,'src/addons/operations/team_dag.rs'),'utf8')
const tasks=readFileSync(path.join(root,'src/addons/operations/jobs.rs'),'utf8')
const delegated=readFileSync(path.join(root,'src/addons/integrations/tool_delegation.rs'),'utf8')
if(!taskDag.includes('pub fn ready_or_block(')||
   !tasks.includes('crate::addons::team_dag::ready_or_block(state,job)')||
   !delegated.includes('crate::addons::team_dag::validate_edges(')||
   !readFileSync(path.join(root,'src/db.rs'),'utf8').includes('idx_team_parent_jobs'))
  throw Error('Lead/Worker DAG lost dependency scheduler or scoped graph index')
const capabilityNegotiation=readFileSync(path.join(root,'src/addons/integrations/model_capabilities.rs'),'utf8')
const providerGateway=readFileSync(path.join(root,'src/addons/integrations/gateway.rs'),'utf8')
const chatProvider=readFileSync(path.join(root,'src/engine/chat/provider.rs'),'utf8')
if(!capabilityNegotiation.includes('pub fn negotiate_tool_mode(')||
   !providerGateway.includes('pub use model_capabilities::')||
   !chatProvider.includes('selected_route.tool_mode=crate::engine::gateway::negotiate_tool_mode('))
  throw Error('Provider/model capability negotiation no longer gates native tool schemas')
const board=readFileSync(path.join(root,'src/addons/integrations/room_board.rs'),'utf8')
const rooms=readFileSync(path.join(root,'src/addons/integrations/rooms.rs'),'utf8')
const boardRoomContext=readFileSync(path.join(root,'src/addons/integrations/chat_room_context.rs'),'utf8')
const dbSource=readFileSync(path.join(root,'src/db.rs'),'utf8')
const dbJobsSource=readFileSync(path.join(root,'src/db/jobs.rs'),'utf8')
const roomCursor=readFileSync(path.join(root,'src/db/room_cursor.rs'),'utf8')
if(!boardAddonIndex.includes('pub mod room_board;')||
   !rooms.includes('crate::addons::room_board::publish(')||
   !boardRoomContext.includes('crate::addons::room_board::context_frame(')||
   !board.includes('operation["toolReceipt"]["verified"]==true')||
   !dbSource.includes('CREATE INDEX IF NOT EXISTS idx_room_agent_cursor_session')||
   !roomCursor.includes('pub fn commit_room_agent_read(')||
   !rooms.includes('state.store.commit_room_agent_read(')||
   !boardRoomContext.includes('room_agent_read(')||
   !dbSource.includes('CREATE INDEX IF NOT EXISTS idx_room_work_source')||
   !dbJobsSource.includes('pub fn room_work_receipts('))
  throw Error('Room work board lost verified receipt provenance or scoped SQLite admission')
// Keep the architecture.md §5/§6 wire and SQLite boundaries from
// silently regressing into UI-only state or model-name guesses.
const roomEventsSource=readFileSync(path.join(root,'src/db/room_events.rs'),'utf8')
const roomApi=readdirSync(path.join(root,'src/api/rooms'))
  .filter(file=>file.endsWith('.rs'))
  .map(file=>readFileSync(path.join(root,'src/api/rooms',file),'utf8'))
  .join('\n')
const roomRouter=readFileSync(path.join(root,'src/api/mod.rs'),'utf8')
const sdkTypeScript=readFileSync(path.join(root,'packages/sdk-typescript/src/index.ts'),'utf8')
if(!dbSource.includes('CREATE TABLE IF NOT EXISTS room_events(')||
   !dbSource.includes('room_events::insert_room_event(')||
   !roomCursor.includes('super::room_events::insert_room_event(')||
   !roomEventsSource.includes('pub struct RoomEvent')||
   !roomEventsSource.includes('pub fn room_events(')||
   !roomRouter.includes('get(rooms::events)')||
   !roomApi.includes('pub async fn events(')||
   !sdkTypeScript.includes('getRoomEvents('))
  throw Error('RoomEvent durable delivery or SDK cursor was removed')
if(!capabilityNegotiation.includes('endpointModelCapabilities')||
   !capabilityNegotiation.includes('endpointCapabilities')||
   !capabilityNegotiation.includes('pub context_window:Option<u64>')||
   !providerGateway.includes('route_caps.context_window')||
   !chatProvider.includes('selected_route.tool_mode=crate::engine::gateway::negotiate_tool_mode('))
  throw Error('Endpoint-model capability or context budget gate was removed')
const adapter=readFileSync(path.join(root,'src/addons/integrations/chat_product.rs'),'utf8')
// Product Host phases are now separate, but every review/approval guarantee
// must still occur in one of the actively compiled phase modules.
const adapterContract=adapter+['model_phase','tool_phase'].map(name=>
  readFileSync(path.join(root,'src/addons/integrations/chat_product',name+'.rs'),'utf8')
).join('\n')
const chatPaths=[
 ['src/engine/chat/runtime.rs',1600],
 ['src/addons/integrations/chat_product.rs',900],
 ['src/addons/integrations/chat_product/model_phase.rs',850],
 ['src/addons/integrations/chat_product/tool_phase.rs',950],
 ['src/addons/integrations/chat_product/round_state.rs',160],
 ['src/engine/chat/provider.rs',900],
 ['src/engine/chat/provider/context_budget.rs',400],
 ['src/engine/chat/provider/compat.rs',550],
 ['src/engine/chat/provider/anthropic.rs',500],
 ['src/engine/chat/provider/codex.rs',600],
 ['src/addons/integrations/mcp.rs',500],
 ['src/addons/integrations/mcp/stdio.rs',350],
 ['src/addons/integrations/mcp/http.rs',500],
 ['src/addons/integrations/mcp/schema.rs',300],
 ['src/addons/strategies/chat_program.rs',1200],
 ['src/engine/chat/runtime/tool_dispatch.rs',900],
 ['src/engine/chat/runtime/finalization.rs',1100],
 ['src/addons/strategies/chat_tool_catalog.rs',600],
 ['src/addons/strategies/chat_adaptation.rs',600],
 ['src/engine/chat/runtime/recovery.rs',350],
 ['src/engine/chat/runtime/tests.rs',1000],
 ['src/engine/chat/provider/tests.rs',1000],
]
for(const [file,maxLines] of chatPaths){
 const full=path.join(root,file)
 if(!existsSync(full))throw Error('Runtime boundary missing: '+file)
 const content=readFileSync(full,'utf8')
 const lines=content.split('\n').length
 if(lines>maxLines)throw Error('Runtime module grew past '+maxLines+' lines: '+file+' ('+lines+')')
}
// File size alone does not enforce responsibility isolation.
if(['fn anthropic_messages(', 'fn codex_input(', 'fn fit_tool_context(']
  .some(marker=>chatProvider.includes(marker)))
  throw Error('Provider dispatcher regained a wire codec or context-budget implementation')
if(!adapter.includes('pub(super) model_round: ModelRound')||
   !adapter.includes('pub(super) tool_round: ToolRound')||
   adapter.includes('pub(super) round_calls: Vec<'))
  throw Error('Product Host lost typed model/tool round boundaries')
const mcpClient=readFileSync(path.join(root,'src/addons/integrations/mcp/http.rs'),'utf8')
const mcpSchema=readFileSync(path.join(root,'src/addons/integrations/mcp/schema.rs'),'utf8')
if(!mcpClient.includes('"server/discover"')||
   !mcpClient.includes('"Mcp-Method"')||
   !mcpClient.includes('modern_params(')||
   !mcpSchema.includes('pub(super) fn projected_headers('))
  throw Error('Modern MCP discovery, routing or parameter admission was lost')

for(const file of ['src/engine/chat/runtime.rs','src/addons/integrations/chat_product.rs',
    'src/engine/chat/runtime/tool_dispatch.rs','src/engine/chat/runtime/finalization.rs']){
 if(/\.all\("execution_operation"\)/.test(readFileSync(path.join(root,file),'utf8')))
   throw Error('Hot-path full tool journal scan reintroduced: '+file)
}

const activeContract=readFileSync(path.join(root,'ENGINE.md'),'utf8')
const harnessContract=readFileSync(path.join(root,'docs/HARNESS.md'),'utf8')
const extensionContract=readFileSync(path.join(root,'docs/EXTENSION-HOST-2026-11-20.md'),'utf8')
for(const source of [activeContract,harnessContract,extensionContract]){
  if(source.includes('crates/dominion-core/src/engine.rs')||
     !source.includes('dominion-algorithms'))
    throw Error('Active architecture docs disagree with the single Rust harness owner')
}
const outcome=readFileSync(path.join(root,'src/engine/chat/outcome.rs'),'utf8')
const driver=readFileSync(path.join(root,'crates/dominion-harness/src/engine.rs'),'utf8')
const legacyDriver=readFileSync(path.join(root,'crates/dominion-algorithms/src/engine.rs'),'utf8')
if(!legacyDriver.includes('pub use dominion_harness::engine::*;')||legacyDriver.includes('fn drive'))throw Error('Duplicate execution loop in algorithm package')
const nativePort=readFileSync(path.join(root,'crates/dominion-core/src/runtime_port.rs'),'utf8')
const executionEvents=readFileSync(path.join(root,'src/events.rs'),'utf8')
if(!existsSync(path.join(root,'crates/dominion-core/src/run_event.rs'))||
   !executionEvents.includes('reference.parent_execution_id=pick(value,"parentExecutionId")')||
   !executionEvents.includes('RunEventRef')||
   !executionEvents.includes('value["runRef"]=json!(reference)'))
  throw Error('Shared run/event identity lost typed durable correlation')
const coreLib=readFileSync(path.join(root,'crates/dominion-core/src/lib.rs'),'utf8')
const algorithmsLib=readFileSync(path.join(root,'crates/dominion-algorithms/src/lib.rs'),'utf8')
if(coreLib.includes('pub mod context;')||
   !algorithmsLib.includes('pub mod context;')||
   !existsSync(path.join(root,'crates/dominion-algorithms/src/context.rs')))
  throw Error('Context projection algorithm returned to infrastructure core')
if(coreLib.includes('pub mod engine;')||
   !coreLib.includes('pub mod runtime_port;')||
   nativePort.includes('pub struct Engine;')||
   !nativePort.includes('pub trait Host: Send')||
   !nativePort.includes('pub trait AgentLoop<H: Host>')||
   !driver.includes('impl<H: Host> dominion_core::runtime_port::AgentLoop<H> for Engine')||
   !driver.includes('pub async fn drive<H: Host>')||
   !driver.includes('dominion_core::runtime_port::'))
  throw Error('Agent iteration logic leaked into core or algorithm crate missing')
const modules=readFileSync(path.join(root,'src/engine/mod.rs'),'utf8')
const allowedExecutionModules=new Set(["effect","chat","capability","verification","recovery","lease","llm","policy","router","run_state","tools","execution_budget","sandbox","workspace_scope"])
const declaredExecutionModules=[...modules.matchAll(/^pub mod ([a-z_]+);$/gm)].map(m=>m[1])
if(declaredExecutionModules.length!==allowedExecutionModules.size||
   declaredExecutionModules.some(m=>!allowedExecutionModules.has(m)))
  throw Error('Optional module added to native execution core; register it under src/addons instead')
const addonIndex=readFileSync(path.join(root,'src/addons/mod.rs'),'utf8')
const strategyPort=readFileSync(path.join(root,'crates/dominion-core/src/strategy.rs'),'utf8')
const strategyOwner=readFileSync(path.join(root,'src/addons/strategies/turn_policy.rs'),'utf8')
if(!strategyPort.includes('pub trait TurnStrategyPort')||
   !strategyPort.includes('pub struct DiscoveryDecision')||
   !strategyPort.includes('pub struct DecompositionDecision')||
   !strategyPort.includes('pub struct ProcedureDecision')||
   !runtime.includes('intelligence.procedure_decision(')||
   !strategyPort.includes('pub struct PlanningDecision')||
   !runtime.includes('intelligence.planning_decision(')||
   !strategyOwner.includes('impl TurnStrategyPort for ScopedAlgorithms')||
   !runtime.includes('crate::addons::runtime_hooks::strategy_port(')||
   runtime.includes('ScopedAlgorithms::new(')||
   !runtime.includes('intelligence.execution_limits(')||
   !runtime.includes('intelligence.decomposition_decision(')||
   !runtime.includes('intelligence.discovery_decision(')||
   !runtime.includes('intelligence.planning_decision(')||
   runtime.includes('crate::engine::decompose::')||
   runtime.includes('"execution.budget"')||
   runtime.includes('"tool.discovery"')||
   runtime.includes('"task.decomposition"')||
   !runtime.includes('../../addons/strategies/chat_tool_catalog.rs'))
  throw Error('Algorithm implementation or selector leaked into native turn loop')
const runtimeHooks=readFileSync(path.join(root,'src/addons/runtime_hooks.rs'),'utf8')
if(!addonIndex.includes('pub mod runtime_hooks;')||
   !runtimeHooks.includes('pub fn prepare_turn(')||
   !runtimeHooks.includes('pub fn strategies_enabled_for_execution(')||
   !runtime.includes('crate::addons::runtime_hooks::prepare_turn(')||
   !runtime.includes('crate::addons::runtime_hooks::after_turn(')||
   runtime.includes('crate::engine::improve::active_values_with_execution('))
  throw Error('Optional strategy lifecycle regained direct core ownership')
const benchmarkRunner=readFileSync(path.join(root,'src/bin/dominion-benchmark.rs'),'utf8')
if(!benchmarkRunner.includes('../addons/strategies/plan_quality.rs')||
   benchmarkRunner.includes('../engine/plan_quality.rs'))
  throw Error('Benchmark must import the extracted plan-quality add-on')
const addonModules=[{"group":"knowledge","name":"agent_growth"},{"group":"knowledge","name":"distill"},{"group":"knowledge","name":"experience"},{"group":"knowledge","name":"learning"},{"group":"knowledge","name":"memory"},{"group":"knowledge","name":"principle"},{"group":"knowledge","name":"reflect"},{"group":"knowledge","name":"room_knowledge"},{"group":"knowledge","name":"skills"},{"group":"strategies","name":"adaptation"},{"group":"strategies","name":"adaptation_loop"},{"group":"strategies","name":"algorithm_eval"},{"group":"strategies","name":"algorithms"},{"group":"strategies","name":"debate"},{"group":"strategies","name":"decompose"},{"group":"strategies","name":"episode"},{"group":"strategies","name":"improve"},{"group":"strategies","name":"plan_quality"},{"group":"strategies","name":"policy_patch"},{"group":"strategies","name":"preflight_fixture"},{"group":"strategies","name":"procedure"},{"group":"integrations","name":"attachments"},{"group":"integrations","name":"bridge"},{"group":"integrations","name":"browser"},{"group":"integrations","name":"channel_adapter"},{"group":"integrations","name":"cli_model"},{"group":"integrations","name":"code_index"},{"group":"integrations","name":"codex_oauth"},{"group":"integrations","name":"dev"},{"group":"integrations","name":"discord"},{"group":"integrations","name":"extensions"},{"group":"integrations","name":"gateway"},{"group":"integrations","name":"mcp"},{"group":"integrations","name":"models"},{"group":"integrations","name":"oauth"},{"group":"integrations","name":"personas"},{"group":"integrations","name":"room_state"},{"group":"integrations","name":"rooms"},{"group":"integrations","name":"telegram"},{"group":"operations","name":"backup_keys"},{"group":"operations","name":"maintenance"},{"group":"operations","name":"remote_backup"},{"group":"operations","name":"vault_rotation"},{"group":"knowledge","name":"compact"},{"group":"strategies","name":"obligation_repair"},{"group":"strategies","name":"program"},{"group":"strategies","name":"reasoning"},{"group":"integrations","name":"delegation_worktree"},{"group":"operations","name":"jobs"},{"group":"operations","name":"wake"},{"group":"operations","name":"job_control"}]
for(const {group,name} of addonModules){
  const suffix=['adaptation','extensions'].includes(name)?name+'/mod.rs':name+'.rs'
  if(!addonIndex.includes('pub mod '+name+';')||
     !addonIndex.includes(group+'/'+suffix)||
     !existsSync(path.join(root,'src/addons',group,suffix))||
     modules.includes('pub mod '+name+';'))
    throw Error('Optional implementation leaked into execution core: '+name)
}
if(!modules.includes('pub use crate::addons::{'))
  throw Error('Product add-on compatibility exports missing')
const quietTurn=modules.match(/pub async fn run_quiet\([\s\S]*?\n\}/)?.[0]
if(!quietTurn||quietTurn.includes('run_quiet_with_stats(')||
   !quietTurn.includes('chat::run_turn_background(')||
   !quietTurn.includes('drain_quiet_events(receiver)'))
  throw Error('Quiet background turns must drain events without collecting discarded tool evidence')
if(!runtime.includes('dominion_agent_sdk::run('))throw Error('Native driver must run product turns')
if(!outcome.includes('pub(super) fn determine_task_outcome(')||!runtime.includes('mod outcome;'))
  throw Error('Outcome policy must remain independently verifiable')
if(/while\s+!\s*(?:self\.)?finished/.test(runtime+adapter))throw Error('Legacy model retry loop reintroduced')
for(const phase of ['initialize','plan','model','verify','dispatch_tool','verify_tools'])
  if(!driver.includes(`host.${phase}(`))throw Error('Native driver missing phase: '+phase)
console.log(`Agent runtime graph OK: ${members.map(p=>p.name).join(', ')}`)
const bootstrap=readFileSync(path.join(root,'src/bootstrap.rs'),'utf8')
if(bootstrap.includes('refresh_free_catalog('))throw Error('Idle provider-model sweep reintroduced')
// Check the transitive finalization and prompt-selection paths, not just
// the file that calls them: an indirect full-history scan is still O(history).
const improvementSource=readFileSync(path.join(root,'src/addons/strategies/improve.rs'),'utf8')
const finalizationUpdates=improvementSource.match(/pub fn execution_updates\([\s\S]*?\n\}/)?.[0]
const activeSelection=improvementSource.match(/pub fn active_values_with_execution\([\s\S]*?\n\}/)?.[0]
const recentBaseline=improvementSource.match(/fn baseline_success\([\s\S]*?\n\}/)?.[0]
if(!finalizationUpdates||
   /\.(?:try_all|all)\((?:"(?:execution_operation|improvement)"|crate::kinds::(?:execution_operation::EXECUTION_OPERATION|improvement::IMPROVEMENT))\)/.test(finalizationUpdates)||
   !finalizationUpdates.includes('store.execution_operations(run_id)')||
   !/try_records_by_ids\((?:"improvement"|crate::kinds::improvement::IMPROVEMENT)/.test(finalizationUpdates))
  throw Error('Indirect full-table history scan returned to task finalization')
if(!activeSelection||
   /\.all\((?:"improvement"|crate::kinds::improvement::IMPROVEMENT)\)/.test(activeSelection)||
   !activeSelection.includes('active_improvements_for_scope(')||
   (activeSelection.match(/choose_for_agent\(/g)||[]).length!==1)
  throw Error('Turn-time strategy catalog may rescan history or select one kernel per candidate')
if(!recentBaseline||
   /\.all\((?:"execution"|crate::kinds::execution::EXECUTION)\)|\.rev\(\)\.take\(40\)/.test(recentBaseline)||
   !/try_recent_records\((?:"execution"|crate::kinds::execution::EXECUTION), 40\)/.test(recentBaseline))
  throw Error('Strategy baseline must use recent indexed execution facts')
if(/pub async fn run_quiet_with_stats\(/.test(modules))
  throw Error('Unused quiet-turn evidence wrapper reintroduced')
const store=[readFileSync(path.join(root,'src/db.rs'),'utf8'),
  ...readdirSync(path.join(root,'src/db')).filter(file=>file.endsWith('.rs'))
    .map(file=>readFileSync(path.join(root,'src/db',file),'utf8'))].join('\n')
const jobs=readFileSync(path.join(root,'src/addons/operations/jobs.rs'),'utf8')
const approval=readFileSync(path.join(root,'src/engine/chat/approval.rs'),'utf8')
if(!store.includes('pub fn pending_approvals(')||!approval.includes('store.pending_approvals('))
  throw Error('Indexed pending-approval expiry was bypassed')
if(!/store\.running_recovery_records\((?:"execution"|crate::kinds::execution::EXECUTION)\)/.test(jobs)||!/store\.running_recovery_records\((?:"execution_operation"|crate::kinds::execution::EXECUTION_OPERATION)\)/.test(jobs))
  throw Error('Restart recovery must not deserialize every completed execution/operation')
if(!jobs.includes('store.uncertain_effect_sessions()')||!store.includes('pub fn uncertain_effect_sessions('))
  throw Error('Crash-uncertain tool effects must be examined once and fail closed')
if(!jobs.includes('context.finish_terminal(')||!jobs.includes('job.finalization_failed'))
  throw Error('Job success must have a durable terminal claim before audit')
const sdkApi=readFileSync(path.join(root,'src/api/sdk.rs'),'utf8')
if(!sdkApi.includes('state.store.reconcile_sdk_effect_once('))
  throw Error('SDK tool reconciliations must be a durable single claim')
if(!sdkApi.includes('state.store.sdk_evidence_for_session(session)')||
    !store.includes('pub fn sdk_evidence_for_session('))
  throw Error('SDK individual run polling must use its session-scoped evidence read')
if(!sdkApi.includes('state.store.sdk_evidence_rows()')||!store.includes('pub fn sdk_evidence_rows('))
  throw Error('SDK status polling must not scan full execution and tool history')
// Old optimizer control loops must not creep back in behind the real journal.
const selectedAlgorithms=readFileSync(path.join(root,'src/addons/strategies/algorithms.rs'),'utf8')
const kernelSource=readFileSync(path.join(root,'crates/dominion-algorithms/src/kernels.rs'),'utf8')
const procedureAlgorithm=readFileSync(path.join(root,'crates/dominion-algorithms/src/procedure.rs'),'utf8')
const procedureHost=readFileSync(path.join(root,'src/addons/strategies/procedure.rs'),'utf8')
if(/\bAppState\b|crate::db|crate::engine|std::fs/.test(procedureAlgorithm)||
 !procedureHost.includes('dominion_algorithms::procedure::evaluate')||
 !procedureHost.includes('check_after(condition,ops,workspace)'))
 throw Error('Procedure decision and native observation boundaries must remain separate')

for(const [host,algorithm] of [['strategies/debate','debate'],['operations/team_orchestrator','team'],['operations/team_dag','team_dag'],['strategies/program','program_revision'],['strategies/chat_tool_catalog','tool_selection'],['strategies/episode','episode']]){
 const adapter=readFileSync(path.join(root,'src/addons/'+host+'.rs'),'utf8')
 const implementation=readFileSync(path.join(root,'crates/dominion-algorithms/src/'+algorithm+'.rs'),'utf8')
 if(!adapter.includes('dominion_algorithms::'+algorithm+'::')||/\bAppState\b|crate::db|crate::engine|std::fs/.test(implementation))
   throw Error('Collaborative decision implementation crossed host boundary: '+algorithm)
}
for(const [host,algorithm] of [['adaptation_loop','adaptation'],['adaptation/diagnostics','diagnostics']]){
 const adapter=readFileSync(path.join(root,'src/addons/strategies/'+host+'.rs'),'utf8')
 const implementation=readFileSync(path.join(root,'crates/dominion-algorithms/src/'+algorithm+'.rs'),'utf8')
 if(!adapter.includes('dominion_algorithms::'+algorithm+'::')||/\bAppState\b|crate::db|crate::engine|std::fs/.test(implementation))
   throw Error('Causal decision kernel crossed host boundary: '+algorithm)
}
for(const [host,algorithm] of [['strategies/decompose','decompose'],['strategies/plan_quality','plan_quality'],['knowledge/reflect','reflection'],['strategies/turn_policy','planning'],['strategies/obligation_repair','obligation_repair']]){
 const adapter=readFileSync(path.join(root,'src/addons/'+host+'.rs'),'utf8')
 const implementation=readFileSync(path.join(root,'crates/dominion-algorithms/src/'+algorithm+'.rs'),'utf8')
 if(!adapter.includes('dominion_algorithms::'+algorithm+'::')||/\bAppState\b|crate::db|crate::engine|std::fs/.test(implementation))
   throw Error('Decision implementation crossed host boundary: '+algorithm)
}
for(const [module,call] of [['memory','memory::rank_authorized'],['experience','rank_authorized(query'],['principle','principle::compose'],['agent_growth','growth::update'],['learning','dominion_algorithms::learning']]){
 const source=readFileSync(path.join(root,'src/addons/knowledge/'+module+'.rs'),'utf8')
 const algorithm=readFileSync(path.join(root,'crates/dominion-algorithms/src/'+(module==='agent_growth'?'growth':module)+'.rs'),'utf8')
 if(!source.includes(call)||/\bAppState\b|crate::db|crate::engine|std::fs/.test(algorithm))throw Error('Knowledge algorithm crossed host boundary: '+module)
}
if(!selectedAlgorithms.includes('select_kernel(records,kind)')||!kernelSource.includes('pub fn select_kernel(')||kernelSource.includes('AppState'))throw Error('Decision kernel must be independent of product storage')
const policySource=readFileSync(path.join(root,'src/engine/policy.rs'),'utf8')
const approvalSource=readFileSync(path.join(root,'src/engine/chat/approval.rs'),'utf8')
const startup=readFileSync(path.join(root,'src/migrations.rs'),'utf8')
if(/\bpub fn (?:meta_improve|propose_candidates)\(/.test(policySource))
  throw Error('Detached optimizer/RSI campaign loop reintroduced')
if(/\bUCB1 over\b|\(2\.0\s*\*\s*\(total\s*\+\s*1\.0\)/.test(selectedAlgorithms))
  throw Error('Obsolete bandit selector reintroduced into active harness')
if(/\.all\("approval"\)/.test(approvalSource))
  throw Error('Tool approval rescans historical decisions')
if(/try_all\("(?:execution|execution_operation)"\)/.test(startup))
  throw Error('Restart migration rescans all completed execution payloads')
if(!store.includes('pub fn algorithms_for_kind(')||
   !selectedAlgorithms.includes('state.store.algorithms_for_kind(kind)'))
  throw Error('Hot-path kernel selection must use indexed per-domain candidates')
if(!store.includes('pub fn legacy_improvements_to_migrate(')||
   !startup.includes('store.legacy_improvements_to_migrate()'))
  throw Error('Legacy improvement migration must not rewrite all records at every startup')
if(!store.includes('pub fn algorithm_usages_for_execution(')||
   !readFileSync(path.join(root,'src/addons/strategies/algorithms.rs'),'utf8')
     .includes('state.store.algorithm_usages_for_execution(execution_id)'))
  throw Error('Algorithm finalization must use indexed run-level usage records')

// Compare actual entry points and account for all extra model calls. A
// preflight/helper loop must not hide provider cost outside the run journal.
const helperSource=readFileSync(path.join(root,'src/engine/llm.rs'),'utf8')
const auxiliaryReceiptSource=readFileSync(path.join(root,'src/engine/llm/receipts.rs'),'utf8')
const finalizationSource=readFileSync(path.join(root,'src/engine/chat/runtime/finalization.rs'),'utf8')
for(const file of ['src/engine/chat/runtime/finalization.rs',
                   'src/addons/strategies/chat_adaptation.rs',
                   'src/addons/strategies/chat_program.rs']){
 const source=readFileSync(path.join(root,file),'utf8')
 if(!source.includes('llm::complete_for_execution(')||
    /llm::complete_for_(?:turn|session)\(/.test(source))
   throw Error('Unattributed auxiliary provider call in: '+file)
}
if(!helperSource.includes('mod receipts;')||
   !helperSource.includes('receipts::begin(')||
   !helperSource.includes('receipts::finish(')||
   !auxiliaryReceiptSource.includes('pub(crate) fn summarize(')||
   !finalizationSource.includes('store.auxiliary_model_calls(execution_id)')||
   !finalizationSource.includes('record["modelAccounting"]')||
   !store.includes('idx_aux_model_call_execution'))
  throw Error('Execution cost accounting no longer includes auxiliary upstream retries')
if(!sdkApi.includes('engine::run_quiet(&state,&request).await')||
   !runtime.includes('dominion_agent_sdk::run(')||
   !sdkApi.includes('record["modelAccounting"]=run["modelAccounting"].clone()'))
  throw Error('SDK/chat execution or cost semantics diverged from common Rust core')

// An evidence-scoped repair directive must be consumed before another paid
// reviewer; unknown external effects cannot enter the automatic retry loop.
if(!finalizationSource.includes('pub(super) fn acceptance_repair(')||
   !adapterContract.includes('let repair = acceptance_repair(&progress, checks, can_retry);')||
   !adapterContract.includes('repair == AcceptanceRepair::Reconcile')||
   !adapterContract.includes('repair != AcceptanceRepair::Reviewer')||
   !adapterContract.includes('if can_retry {'))
  throw Error('Verifier-grounded repair escalation or uncertain-effect stop was bypassed')
// Delegated work must reuse the shared budget and journal. Historical
// child results are bounded in SQLite, never fetched from the entire archive.
const delegateSource=readFileSync(path.join(root,'src/addons/integrations/tool_delegation.rs'),'utf8')
const toolSource=readFileSync(path.join(root,'src/engine/tools.rs'),'utf8')
for(const addon of ['native_tools.rs','native_web.rs','native_github.rs',
                    'tool_delegation.rs','tool_github_repositories.rs','tool_github_replace.rs']){
  if(!existsSync(path.join(root,'src/addons/integrations',addon)))
    throw Error('Optional native tool module missing: '+addon)
}
if(toolSource.includes('async fn github_api(')||
   toolSource.includes('async fn web_search(')||
   !toolSource.includes('other => native_tools::execute(ctx,other,args).await'))
  throw Error('Remote connector implementation reintroduced into native tool executor')
const capabilitySource=readFileSync(path.join(root,'src/engine/capability.rs'),'utf8')
const dispatchSource=readFileSync(path.join(root,'src/engine/chat/runtime/tool_dispatch.rs'),'utf8')
const delegatedResult=delegateSource.match(/pub\(super\) fn task_payload\([\s\S]*?\n\}/)?.[0]
if(!delegatedResult||
   /\.all\("execution_operation"\)|\.session_execution_operations\(/.test(delegatedResult)||
   !delegatedResult.includes('recent_completed_session_operations(session_id, 20)')||
   !store.includes('idx_completed_operation_session_recent'))
  throw Error('Delegated result again loads the historical operation archive')
if(!toolSource.includes('pub(crate) use delegation::{profile_tool_allowed, profile_tool_visible}')||
   !delegateSource.includes('pub(crate) fn profile_tool_allowed(')||
   !runtime.includes('profile_tool_visible(&session,tool_name(tool))')||
   !capabilitySource.includes('profile_tool_allowed(&session,name,&arguments)')||
   !dispatchSource.includes('let role_admitted = tools::profile_tool_allowed(session, &call.name, &arguments)')||
   !dispatchSource.includes('extensions::tool_allowed(')||
   !dispatchSource.includes('if !role_admitted || effect_block.is_some()'))
  throw Error('Task-role tool admission can be bypassed by catalog/discovery/approval')

// Backend extension boundary: provider discovery, optional knowledge and
// channel drivers must not regain direct dependencies from the Rust chat loop.
const extensionHost=readFileSync(path.join(root,'src/addons/integrations/extensions/mod.rs'),'utf8')
const extensionTools=readFileSync(path.join(root,'src/addons/integrations/extensions/tools.rs'),'utf8')
const extensionKnowledge=readFileSync(path.join(root,'src/addons/integrations/extensions/knowledge.rs'),'utf8')
const extensionChannels=readFileSync(path.join(root,'src/addons/integrations/extensions/channels.rs'),'utf8')
const extensionJobs=readFileSync(path.join(root,'src/addons/integrations/extensions/jobs.rs'),'utf8')
const privateContext=readFileSync(path.join(root,'src/addons/knowledge/chat_context.rs'),'utf8')
const roomContext=readFileSync(path.join(root,'src/addons/integrations/chat_room_context.rs'),'utf8')
const apiRoutes=readFileSync(path.join(root,'src/api/mod.rs'),'utf8')
if(!addonIndex.includes('pub mod extensions;')||
   !extensionHost.includes('pub enum Extension')||
   !extensionHost.includes('pub fn enabled(')||
   !extensionHost.includes('pub fn tool_allowed(')||
   !extensionTools.includes('pub async fn external(')||
   !extensionTools.includes('pub async fn invoke_mcp(')||
   !extensionKnowledge.includes('pub fn memory_context(')||
   !extensionChannels.includes('pub fn start_inbound(')||
   !extensionJobs.includes('pub async fn run('))
  throw Error('Backend optional-extension host or its typed providers are missing')
if(/mcp::definitions\(|mcp::call\(/.test(runtime+adapter+dispatchSource)||
   !runtime.includes('extensions::tools::external(')||
   !adapterContract.includes('extensions::tools::catalog(')||
   !dispatchSource.includes('extensions::tools::invoke_mcp(')||
   !capabilitySource.includes('extensions::tools::catalog('))
  throw Error('Core chat/discovery regained a direct MCP server dependency')
if(!privateContext.includes('extensions::knowledge::memory_context(')||
   !roomContext.includes('extensions::knowledge::memories_for_room(')||
   !roomContext.includes('extensions::knowledge::visible_skills(')||
   !toolSource.includes('extensions::tool_allowed('))
  throw Error('Optional memory/skills bypass the extension gate')
if(!bootstrap.includes('extensions::channels::start_inbound(')||
   !jobs.includes('extensions::channels::start_outbound(')||
   !jobs.includes('extensions::jobs::run(')||
   !apiRoutes.includes('/api/extensions/runtime')||
   !apiRoutes.includes('/api/sessions/:id/extensions'))
  throw Error('Messenger or extension policy is no longer owned by the backend extension host')
