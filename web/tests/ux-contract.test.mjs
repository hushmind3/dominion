import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync,readdirSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {resolve,dirname} from 'node:path'

const dir=dirname(fileURLToPath(import.meta.url))
const read=(path)=>readFileSync(resolve(dir,path),'utf8')
// uiExtra pack is split into uiExtraKo1..N/uiExtraEn1..N chunks (ratchet line limit).
const readUiExtraPack=()=>readdirSync(resolve(dir,'../src/i18n')).filter(f=>/^uiExtra(Ko|En)\d+\.ts$/.test(f)).sort().map(f=>read('../src/i18n/'+f)).join('\n')

// UX contract: tabs sit on one line at the very top of their page,
// no toggle duplicates a tab, status values are never rendered raw in
// English, and cards do not pad empty space just to line up.
test('agents and memory tabs are the single top line, no headline stack',()=>{
 for(const file of ['../src/pages/Agents.tsx','../src/pages/Memory.tsx']){
  const page=read(file)
  const tab=page.search(/<nav[^>]*aria-label|role="tablist"/)
  assert.ok(tab>=0,`${file}: tab line exists`)
  assert.doesNotMatch(page,/<Headline/,`${file}: no title stack under the tabs`)
 }
 // Headline itself is one line everywhere it remains.
 assert.doesNotMatch(read('../src/components/UI.tsx').match(/export function Headline[^\n]*/)[0],/eyebrow|description/)
})

test('market has no installed-only toggle duplicating the installed tab',()=>{
 const catalog=read('../src/pages/extensions/PluginCatalog.tsx')
 assert.doesNotMatch(catalog,/setInstalledOnly|설치된 항목만/)
 assert.match(read('../src/pages/Market.tsx'),/initialInstalledOnly/)
})

test('status values are translated, never rendered raw',()=>{
 for(const file of [
  '../src/components/NativeAgentPanel.tsx',
  '../src/components/TeamWorkflowPanel.tsx',
  '../src/components/RemoteWorkPanel.tsx',
  '../src/components/ConnectedAccounts.tsx',
 ]){
  assert.doesNotMatch(read(file),/>\{[^}]*\.status\}</,`${file}: raw status`)
 }
 assert.doesNotMatch(read('../src/pages/Channels.tsx'),/return statusKeys\[status\]\?t\(statusKeys\[status\]\):status/)
 assert.doesNotMatch(read('../src/pages/Rooms.tsx'),/labels\[status\]\?t\(labels\[status\]\):status/)
})

test('market cards do not pad empty space to line up',()=>{
 assert.doesNotMatch(read('../src/pages/extensions/PluginCatalog.tsx'),/min-h-\[132px\]|min-h-\[2\.6em\]/)
 assert.doesNotMatch(read('../src/pages/extensions/StandardMarket.tsx'),/min-h-\[3\.9em\]|>(Skills|Commands|Agents)</)
})

test('korean labels do not leak english chrome',()=>{
 assert.doesNotMatch(read('../src/i18n/ko.ts'),/'conn\.oauthClientSecret': 'Client Secret'/)
 assert.doesNotMatch(read('../src/pages/Rooms.tsx'),/aria-label="Team 작업"/)
})

test('model tabs stay on one line',()=>{
 const explorer=read('../src/components/ModelExplorer.tsx')
 assert.doesNotMatch(explorer,/flex flex-wrap items-center gap-1">\{.*viewTabs/)
 assert.match(explorer,/flex-nowrap[^"]*overflow-x-auto[^"]*">\{.*viewTabs/)
 assert.doesNotMatch(read('../src/pages/Models.tsx'),/flex flex-wrap gap-1">\{\(\['all'/)
})

test('market only shows installable items, no dead install buttons',()=>{
 const catalog=read('../src/pages/extensions/PluginCatalog.tsx')
 assert.match(catalog,/const installable=/)
 assert.match(catalog,/installable\(item\)\?<InstallButton/)
 assert.match(catalog,/!item\.installed&&installable\(item\)&&<InstallButton/)
 const standard=read('../src/pages/extensions/StandardMarket.tsx')
 assert.match(standard,/filter\(entry=>entry\.resolved/)
 assert.doesNotMatch(standard,/disabled=\{!installable/)
 const trends=read('../src/pages/extensions/TrendFeed.tsx')
 // Trend hub rows link out to their hub; only GitHub repos get an install button.
 assert.match(trends,/githubRepo\(item\.url\)&&<Button/)
 assert.match(trends,/sourceLabel\(item\.source\)/)
 assert.doesNotMatch(read('../src/pages/Market.tsx'),/SDK 플러그인/)
})

test('disconnected payment and login are not dead buttons',()=>{
 const cloud=read('../src/components/DominionCloudAccount.tsx')
 assert.doesNotMatch(cloud,/결제 준비 중|설정 확인 중|운영자 결제 키/)
 assert.match(cloud,/billing\?\.checkout_enabled/)
})

test('cloud session is never stored in the browser',()=>{
 // The session lives in the engine vault; account calls go through its
 // proxy. Nothing may write the session to web storage or send it as a
 // bearer token from the page, where external SDK scripts could read it.
 for(const file of ['../src/components/DominionCloudAccount.tsx','../src/components/CloudAppConnections.tsx','../src/components/CloudLinkPanel.tsx']){
  const src=read(file)
  assert.doesNotMatch(src,/localStorage\.setItem|sessionStorage\.setItem\(LEGACY|Authorization:'Bearer '/,file)
 }
 const cloud=read('../src/components/DominionCloudAccount.tsx')
 for(const path of ['billing','identity','identity/start','identity/confirm','billing/checkout','billing/confirm','models'])
  assert.match(cloud,new RegExp('/api/cloud/proxy/'+path.replace('/','\\/')),path)
 assert.match(read('../src/components/CloudAppConnections.tsx'),/\/api\/cloud\/proxy\/apps/)
})

test('cards do not pad empty space to line up',()=>{
 for(const file of [
  '../src/components/OAuthConnectionCard.tsx',
  '../src/components/ConnectedAccounts.tsx',
  '../src/pages/agents/AgentCard.tsx',
  '../src/pages/extensions/StandardMarket.tsx',
 ]){
  assert.doesNotMatch(read(file),/mt-auto/,`${file}: mt-auto padding`)
 }
 assert.doesNotMatch(read('../src/pages/Models.tsx'),/items-stretch/)
 assert.doesNotMatch(read('../src/pages/Agents.tsx'),/items-stretch/)
 assert.doesNotMatch(read('../src/components/ModelExplorer.tsx'),/min-h-48/)
})

test('raw english status and jargon do not leak in korean ui',()=>{
 assert.doesNotMatch(read('../src/pages/Rooms.tsx'),/labels\[job\.status\]\?t\(labels\[job\.status\]\):job\.status/)
 assert.doesNotMatch(read('../src/pages/Rooms.tsx'),/item\.verification\|\|'unverified'/)
 assert.doesNotMatch(read('../src/components/ModelExplorer.tsx'),/>\{selectedJob\.status\}/)
 assert.doesNotMatch(read('../src/i18n/index.ts'),/: kind\n|: event\n/)
 const ko=read('../src/i18n/ko.ts')
 assert.doesNotMatch(ko,/'Client ID'|'Account ID'|OAuth \/ CLI|인박스|엔드포인트|메타데이터/)
})

// UX audit 2026-12-14 (25 items): fixed 1 api non-JSON raw/English body,
// 2 api HTTP fallback, 3 chat goal_progress raw event/status, 4 chat
// compaction raw message, 5 remote worker raw status, 6 algorithm raw
// status, 7 algorithm dimension kind/recommendation raw, 8 operations raw
// operation error, 9 rooms whole-operation JSON, 10 persona dialog empty
// padding + raw error, 11 execution monitor empty py-8, 12 preset grid
// empty py-8, 13 model explorer mt-auto card padding, 14 channels mt-auto,
// 15 ko Webhook/README/browser_control chrome, 16 Notice hardcoded retry,
// 17 micro/tiny font below floor, 18 disabled file picker without reason,
// 19 cloud duplicate management tab (Models owns the tab line).
// Loop8 round6 remainder: market developer panel moved to settings 고급,
// settings triple-nesting replaced by a section list, tab-top headline
// stacks removed, permission modes unified with chat, room numeric inputs
// and the 기본 연결 master switch removed. confirm() migration stays a
// separate stage.
test('internal errors and raw status never reach the screen',()=>{
 assert.doesNotMatch(read('../src/api.ts'),/Server response is not JSON|'HTTP ' \+ res\.status/)
 assert.doesNotMatch(read('../src/pages/Chat.tsx'),/event:event\.event|String\(event\.message\)/)
 assert.doesNotMatch(read('../src/components/RemoteWorkPanel.tsx'),/\{worker\.status\}/)
 assert.doesNotMatch(read('../src/pages/memory/AlgorithmManager.tsx'),/scalar\(r\.status\)|scalar\(d\.kind\)|scalar\(d\.recommendation\)/)
 assert.doesNotMatch(read('../src/pages/Operations.tsx'),/>\{operation\.error\}</)
 assert.doesNotMatch(read('../src/pages/Rooms.tsx'),/JSON\.stringify\(operation/)
 assert.doesNotMatch(read('../src/pages/agents/PersonaImportDialog.tsx'),/>\{profile\.error\}</)
})
test('empty states and cards do not pad, fonts stay above floor',()=>{
 for(const f of ['../src/features/models/ProviderPresetGrid.tsx','../src/pages/agents/PersonaImportDialog.tsx'])
  assert.doesNotMatch(read(f),/py-(7|8|10) (text-center|text-muted)/,f)
 for(const f of ['../src/components/ModelExplorer.tsx','../src/pages/Channels.tsx'])
  assert.doesNotMatch(read(f),/mt-auto/,f)
 const tokens=read('../src/design-system/tokens.css')
 assert.match(tokens,/--text-ui-micro: 11px/)
 assert.match(tokens,/--text-ui-tiny: 12px/)
})
test('no duplicate cloud tab line, disabled picker explains itself',()=>{
 assert.doesNotMatch(read('../src/components/DominionCloudAccount.tsx'),/hideManagementNavigation|모델 연결 관리/)
 assert.match(read('../src/components/modelExplorerViews.tsx'),/models\.pickUnavailable/)
 const ko=read('../src/i18n/ko.ts')
 assert.doesNotMatch(ko,/Webhook 경로|README|browser_control/)
 assert.doesNotMatch(read('../src/components/UI.tsx'),/'다시 시도'/)
})

test('market has no developer panel, settings has no triple nesting',()=>{
 assert.doesNotMatch(read('../src/pages/Market.tsx'),/SdkIntegrationPanel|개발자 플러그인/)
 const ops=read('../src/pages/Operations.tsx')
 assert.match(ops,/settingsTab==='advanced'&&<><FoldedPanel[\s\S]*<SdkIntegrationPanel\/>/)
 assert.doesNotMatch(ops,/ops\.settings\.(remoteSummary|backupSummary|featuresSummary)/)
 assert.match(ops,/settingsTab==='remote'/)
 // one permission vocabulary on both screens
 for(const mode of ['plan','request','workspace','auto','full'])
  assert.match(ops,new RegExp(`chat\\.perm\\.${mode}\\.label`))
 assert.doesNotMatch(read('../src/components/ExtensionRuntimeControls.tsx'),/connectors|기본 연결/)
 assert.doesNotMatch(read('../src/pages/Rooms.tsx'),/rooms\.rounds|rooms\.tokenBudget|대화 문맥 목표/)
 assert.doesNotMatch(read('../src/pages/Home.tsx'),/ExecutionMonitor|dashboard\.subtitle/)
})

// Loop13: one consumer chat is the center. The first screen introduces
// the group experience conversationally and jumps to the group tab;
// settings and technical figures stay off the chat/room headers, and
// controls that cannot act are not rendered as dead disabled UI.
test('first screen onboards into groups, headers hide settings and jargon',()=>{
 const empty=read('../src/pages/chat/EmptyChatState.tsx')
 assert.match(empty,/onOpenRooms/)
 assert.match(empty,/chat\.groupTitle/)
 assert.match(empty,/chat\.groupDesc/)
 assert.match(read('../src/pages/Chat.tsx'),/onOpenRooms=\{\(\)=>switchMode\('rooms'\)\}/)
 const ko=read('../src/i18n/ko.ts')
 assert.match(ko,/'chat\.groupOpen': '그룹으로 가기'/)
 assert.doesNotMatch(ko,/'chat\.connectApi': 'API/)
 assert.doesNotMatch(ko,/'chat\.newChatDesc': '[^']*개발 작업/)
 // Room header: no always-visible token figure, no system-prompt entry;
 // that entry lives inside group settings instead.
 const rooms=read('../src/pages/Rooms.tsx')
 assert.doesNotMatch(rooms,/usage\.sessionTotal/)
 assert.doesNotMatch(rooms,/rosterToggleCls\} title=\{t\('rooms\.systemPromptHint'\)\}/)
 assert.match(rooms,/onClick=\{\(\)=>void openPrompt\(\)\}><FileText size=\{14\}\/>\{t\('rooms\.systemPrompt'\)\}/)
 // Chat header: unload renders only when a local model is loaded.
 const chat=read('../src/pages/Chat.tsx')
 assert.match(chat,/\{\(runtime\.status==='ready'\|\|unloading\)&&<Button[^>]*chat\.unload/)
 assert.doesNotMatch(chat,/disabled=\{unloading\|\|runtime\.status!=='ready'\}/)
})

// Loop14 consumer contract: settings never ask the user to type a
// number. Limits are named presets (connect/allow style buttons);
// the system maps the preset to a value.
test('no numeric inputs anywhere in the consumer UI',()=>{
 const walk=(path)=>readdirSync(resolve(dir,path),{withFileTypes:true})
  .flatMap(entry=>entry.isDirectory()?walk(`${path}/${entry.name}`)
   :entry.name.endsWith('.tsx')?[`${path}/${entry.name}`]:[])
 for(const file of walk('../src')){
  assert.doesNotMatch(read(file),/type="number"|type="range"|inputMode="numeric"|\?'number'/,
   `${file}: typed number setting`)
 }
 assert.match(read('../src/components/Primitives.tsx'),/export function PresetChoice/)
 // Loop16: dynamic connection schemas cannot smuggle typed numbers or
 // raw JSON back in; numbers become presets, booleans become allow/off.
 const config=read('../src/pages/extensions/PluginConfiguration.tsx')
 assert.match(config,/PresetChoice/)
 assert.doesNotMatch(config,/JsonField|JSON\.parse/)
})

// Loop26: one chat, settings behind. Provider/model/local/reasoning/mode
// controls live inside conversation settings; the header only offers a
// connect action when nothing is connected, and the composer stays clean.
test('chat header and composer hide model and mode pickers',()=>{
 const chat=read('../src/pages/Chat.tsx')
 const header=chat.slice(chat.indexOf('<header'),chat.indexOf('</header>'))
 assert.doesNotMatch(header,/ModelPicker|chat\.selectProvider|chat\.localModel|ReasoningSelect/)
 assert.doesNotMatch(header,/openModels|ConversationSwitch|nav\.settings/)
 const composer=chat.slice(chat.indexOf('<form onSubmit={send}'),chat.indexOf('<ConversationSettings'))
 assert.doesNotMatch(composer,/ReasoningSelect|대화 모드 및 에이전트 선택|ModelPicker/)
 assert.match(chat,/extraControls=\{<>[\s\S]*대화 모드 및 에이전트 선택[\s\S]*<ModelPicker[\s\S]*<ReasoningSelect[\s\S]*chat\.localModel/)
 assert.match(read('../src/components/ConversationSettings.tsx'),/extraControls\?:ReactNode/)
})

// Front loop2: explore + library interiors stay consumer-quiet — white,
// narrow column, short tab words, creation form and filters/meta folded.
test('explore and library interiors stay quiet',()=>{
 const market=read('../src/pages/Market.tsx')
 assert.match(market,/bg-white/)
 assert.match(market,/max-w-3xl/)
 assert.doesNotMatch(market,/AI 트렌드/)
 const memory=read('../src/pages/Memory.tsx')
 assert.match(memory,/max-w-3xl/)
 assert.match(memory,/adding/)
 assert.match(memory,/divide-y/)
 assert.doesNotMatch(memory,/xl:grid-cols-2/)
 assert.doesNotMatch(memory,/학습 기록|기본 지시문/)
})

// Loop34: settings sorted by frequency/risk — general first, management
// screens last behind a divider, narrow white column, quiet divided rows.
test('settings general first, management last',()=>{
 const ops=read('../src/pages/Operations.tsx')
 assert.match(ops,/max-w-3xl bg-white/)
 assert.ok(ops.indexOf("key=\"general\"")<ops.indexOf("'nav.home'"),'general before management links')
 assert.ok(ops.indexOf("key=\"advanced\"")<ops.indexOf("'nav.home'"),'management after advanced')
 assert.match(ops,/divide-y divide-divider-soft" role="radiogroup"/)
})

// Loop35 + stage20: system tab density — every panel folds behind a
// specific label and mounts only when opened (consumer: settings quiet).
test('system tab folds rare panels',()=>{
 const ops=read('../src/pages/Operations.tsx')
 const system=ops.slice(ops.indexOf("{settingsTab==='system'&&"),ops.indexOf("{settingsTab==='advanced'&&"))
 assert.match(system,/<QuarantinePanel\/>/)
 assert.match(system,/<SessionProfilesPanel\/>/)
 assert.match(system,/<SearchConnectPanel\/>/)
 for(const label of ['업데이트','상태 점검','컴퓨터 조작','설치','검증 기록'])
  assert.ok(system.includes(`label={tx('ops.`),label)
 assert.equal((system.match(/<FoldedPanel/g)||[]).length,8)
 assert.match(ops,/function FoldedPanel[\s\S]*\{open&&/)
})

test('catalog is a quiet ranked list, not a stuffed card grid',()=>{
 const catalog=read('../src/pages/extensions/PluginCatalog.tsx')
 assert.match(catalog,/divide-y divide-divider/)
 assert.doesNotMatch(catalog,/auto-fill,minmax\(250px|hover:-translate-y|gridItems\.length\}<\/span>/)
})

// Loop38: background work is a quiet tray, not a dashboard. Chat stays
// usable while jobs run; the tray renders nothing when idle, one line
// while active, and active-first rows only when expanded.
test('background tray stays quiet and chat-first',()=>{
 const trayJobs=readFileSync(new URL('../src/components/backgroundTrayJobs.ts',import.meta.url),'utf8')
const tray=read('../src/components/BackgroundTray.tsx')+'\n'+trayJobs
 assert.match(tray,/if\(running===0&&pending===0&&needsYou===0&&recentDone===0&&recentFailed===0&&!outcome\)return null/)
 assert.match(tray,/bgtray.done.e9b450/)
 assert.match(tray,/outcome!=='done'/) // only done self-clears
 assert.match(tray,/setTimeout\(\(\)=>setOutcome\(null\),60000\)/)
 assert.match(tray,/bgtray.needs.a.look.ddb0e5/) // failure never wears the done label
 assert.match(tray,/status==='failed'/)
 assert.match(tray,/bgtray.working.v0.3e6f5b/)
 assert.match(tray,/bgtray.needs.approval.v0.a42ed1/)
 // Needs-you first: failure rows outrank running, approval label leads.
 assert.match(tray,/job\.status==='failed'\?0:NEEDS_YOU\.has\(job\.status\|\|''\)\?1:quiet\(job\)\?2:ACTIVE\.has/)
 assert.ok(tray.indexOf('bgtray.needs.approval.v0.a42ed1')<tray.indexOf('bgtray.working.v0.3e6f5b'))
 assert.match(tray,/\.slice\(0,5\)/)
 // Loop44: needs-you is decided where it is seen. Routine approvals
 // resolve inline from the tray row; individual-only ones open the
 // full effect card. Waiting time is said in plain words.
 assert.match(tray,/resolveApproval\(id,allow\)/)
 assert.match(tray,/card\?\.batchable&&!item\.card\?\.individualOnly/)
 assert.match(tray,/bgtray.look.closely.then.decide.3ce8bf/)
 assert.match(tray,/bgtray.waiting.v0.m.86d092/)
 // Loop45: a long-quiet run says so plainly, with elapsed time, and
 // never claims to be stuck without evidence.
 assert.match(tray,/bgtray.no.news.for.a.while.a480e6/)
 assert.match(tray,/ageMin\(job\.updatedAt\)>=10/)
 assert.match(tray,/runningSpan\(job\)/)
 assert.doesNotMatch(tray,/멈췄|stuck/)
 // Loop46: stopping is offered where the work is seen. Only the
 // statuses the server can cancel get a button, confirm comes first,
 // and a user-stopped job is labelled stopped — never done or failed.
 assert.match(tray,/const stoppable=ACTIVE\.has\(job\.status\|\|''\)/)
 assert.match(tray,/post\('\/api\/jobs\/'\+encodeURIComponent\(job\.id\)\+'\/cancel',\{\}\)/)
 assert.match(tray,/jobcard.stop.this.task.80cf4e/)
 assert.match(tray,/bgtray.stopped.51e911/)
 assert.match(tray,/fresh\('cancelled'\)\?'stopped'/)
 assert.match(tray,/outcome!=='done'&&outcome!=='stopped'/) // stopped self-clears like done
 // Loop47: parallel work must not mean parallel clicking. Routine
 // approvals allow as one confirmed group, sequentially, stopping at
 // the first failure; individual-only ones never join the group, and
 // approvals past the visible three are counted, not hidden.
 assert.match(tray,/routineApprovals=sortedApprovals\.filter\(item=>item\.card\?\.batchable&&!item\.card\?\.individualOnly\)/)
 assert.match(tray,/for\(const item of routineApprovals\)await resolveApproval\(item\.id,true\)/)
 assert.match(tray,/stage31\.batch\.confirm/)
 assert.match(tray,/stage31\.more\.approvals/)
 // Loop48: a failed row says why in one plain, redacted line where
 // it is seen; no blind retry button repeats side effects.
 assert.match(tray,/job\.status==='failed'&&job\.error/)
 assert.match(tray,/redactInlineCredentials\(translateError\(job\.error\)\)/)
 assert.doesNotMatch(tray,/다시 시도|Retry/)
 // Loop49: parallel work past the visible five rows is counted in
 // the overflow line, never silently hidden behind the glance.
 assert.match(tray,/hiddenJobs=sortedJobs\.length-rows\.length/)
 assert.match(tray,/stage31.more.tasks/)
 // Loop50: handback, not a silent done — a completed row shows one
 // redacted line of what came out where it is seen.
 assert.match(tray,/resultGist\(job\)/)
 assert.match(tray,/job\.result\?\.summary\|\|job\.result\?\.answer/)
 assert.match(tray,/redactInlineCredentials\(raw\.split/)
 // Loop51: steering where the work is seen — a running job is
 // redirected from its tray row without stopping it, and the ack
 // honestly says it applies from the next step, not instantly.
 assert.match(tray,/steerable=ACTIVE\.has\(job\.status\|\|''\)/)
 assert.match(tray,/bgtray.redirect.58cfcd/)
 assert.match(tray,/post\('\/api\/jobs\/'\+encodeURIComponent\(job\.id\)\+'\/steer'/)
 assert.match(tray,/\{instruction,mode:'append'\}/)
 assert.match(tray,/bgtray.sent.applies.from.the.next.step.821185/)
 assert.ok(tray.indexOf('sortedApprovals.slice(0,3)')<tray.indexOf('rows.map(job=>'))
 // Loop52: longest-waiting approval first — the visible three are the
 // oldest requests, and a missing timestamp never jumps the queue.
 assert.match(tray,/sortedApprovals=\[\.\.\.approvals\]\.sort/)
 assert.match(tray,/a\.requestedAt\|\|'9999'/)
 // Loop53: a quiet run outranks fresh active work in the glance —
 // running is a state, not proof of progress, and the job with no
 // news must not hide behind newer rows. Never labelled stalled.
 assert.match(tray,/quiet=\(job:TrayJob\)=>ACTIVE\.has/)
 assert.match(tray,/job\.status==='failed'\?0:NEEDS_YOU\.has\(job\.status\|\|''\)\?1:quiet\(job\)\?2:ACTIVE\.has/)
 // Loop57: halted-for-a-person work (review, resume, uncertain
 // outcome, approval) is needs-you in the tray too — it outranks
 // quiet/fresh rows, keeps the needs-a-look line on transition,
 // and is never just "recorded".
 assert.match(tray,/NEEDS_YOU=new Set\(\['needs_review','interrupted','in_doubt','awaiting_approval'\]\)/)
 assert.match(tray,/\[\.\.\.NEEDS_YOU\]\.some\(fresh\)/)
 assert.match(tray,/needs_review:tx\('bgtray.needs.a.look.ddb0e5x'\)/)
 assert.match(tray,/interrupted:tx\('bgtray.resume.needed.b95e00'\)/)
 assert.doesNotMatch(tray,/type="number"|토큰|token/i)
 const shell=read('../src/components/WorkspaceShell.tsx')
 assert.match(shell,/<BackgroundTray running=\{running\} pending=\{pending\} needsYou=\{needsYou\} needsYouOldest=\{needsYouOldest\} recentDone=\{recentDone\}/)
 // Loop59: needs-you names the oldest wait, not just the count —
 // same ten-minute rule as the approval queue; fresh halts stay quiet.
 assert.match(tray,/needsYouOldest>=10/)
 assert.match(tray,/bgtray.oldest.v0.m.3052af/)
 // Loop60: failed/halted rows are a decision queue — longest-waiting
 // first, so the oldest halt is visible, not buried past five rows.
 // Loop61: quiet rows join that queue longest-silent first, so the
 // stalest run is not buried behind fresher quiet rows.
 assert.match(tray,/rank\(a\)<=2/)
 assert.match(tray,/stamp\(a\)\|\|'9999'\)\.localeCompare\(stamp\(b\)\|\|'9999'\)/)
 // Loop58: halted work persists in the glance until resolved — the
 // server counts it, so it cannot vanish two minutes after stopping
 // while spoken status still names it.
 assert.match(tray,/bgtray.needs.a.look.v0.ad55b7/)
 assert.match(shell,/const count=entry\.id==='settings'\?pending:0/)
 // Loop62: status answers state, step progress and needs-you.
 // Steps show only when the plan size is recorded; no fake %.
 assert.match(tray,/stepTotal\?:number/)
 assert.match(tray,/bgtray.v0.of.v1.steps.done.f37239/)
 assert.match(tray,/Math\.min\(job\.stepIndex\|\|0,total\)/)
 assert.doesNotMatch(tray,/stepTotal[^\\n]*%|%[^\\n]*stepTotal/)
 // Loop63: finished rows show fixed duration from start/end stamps.
 assert.match(tray,/finishedSpan\(job\)/)
 assert.match(tray,/bgtray.took.v0.m.455f5e/)
 // Loop64: every active status is stoppable where it is seen —
 // planning/reviewing/repairing included, not just queued/running.
 assert.match(tray,/const stoppable=ACTIVE\.has\(job\.status\|\|''\)/)
 // Loop65: halted rows carry their own wait, like approval rows.
 assert.match(tray,/haltedSpan\(job\)/)
 assert.match(tray,/NEEDS_YOU\.has\(job\.status\|\|''\)/)
 // Loop66: a failed row says how long ago it stopped, not only
 // how long it ran — stale failures must not look fresh.
 assert.match(tray,/bgtray.v0.m.ago.d9297c/)
 assert.match(tray,/job\.status!=='failed'\)return took/)
 // Loop67: a completion from the last hour stays in the glance as
 // a handback (server count), even after reload or being away;
 // it rides beside running work, not only after everything ends.
 assert.match(tray,/recentDone>0/)
 assert.match(tray,/bgtray.v0.done.results.ready.857551/)
 const app=read('../src/App.tsx')
 assert.match(app,/recentDone\?:number/)
 assert.match(app,/setRecentDone\(Number\(status\.recentDone\)\|\|0\)/)
 // Loop68: failure follows the same one-hour handback rule —
 // away or reloaded must not erase news the user must handle.
 assert.match(tray,/recentFailed>0/)
 assert.match(tray,/bgtray.v0.failed.needs.a.look.0ddf93/)
 assert.match(app,/recentFailed\?:number/)
 assert.match(app,/setRecentFailed\(Number\(status\.recentFailed\)\|\|0\)/)
 // Loop70: queued is accepted, not started — the glance splits it
 // from working and never spins for a queue alone.
 assert.match(tray,/queued>0/)
 assert.match(tray,/bgtray.waiting.to.start.v0.2f620f/)
 assert.match(tray,/bgtray.working.v0.3e6f5b/)
 assert.match(tray,/running-queued>0\?'animate-spin'/)
 assert.match(app,/queued\?:number/)
 assert.match(app,/setQueued\(Number\(status\.queued\)\|\|0\)/)
})

// Loop39: ask progress by talking. Status reads job records through
// the setup command; it never starts or interrupts a turn, and works
// before any model is connected.
test('work status by talking, without interrupting',()=>{
 const chat=read('../src/pages/Chat.tsx')
 assert.match(chat,/어디까지 \(됐\|진행\)/)
 assert.match(chat,/\/api\/setup\/command/)
 assert.ok(chat.indexOf('어디까지')<chat.indexOf("if(!providerId)"),'status before model gate')
 const rooms=read('../src/pages/Rooms.tsx')
 assert.match(rooms,/어디까지 \(됐\|진행\)/)
})

// Consumer P0: group header/composer quiet, market choosable-only,
// settings built-ins and model developer fields folded behind details.
test('consumer P0 surfaces stay quiet',()=>{
 const rooms=read('../src/pages/Rooms.tsx')
 const header=rooms.slice(rooms.indexOf('<header className="flex h-14'),rooms.indexOf('</header>'))
 assert.doesNotMatch(header,/ConversationSwitch|overflow-x-auto|sharedKnowledge|rooms\.reset|nav\.settings/)
 const composer=rooms.slice(rooms.indexOf('<form className={composerClass}'),rooms.indexOf('</form>'))
 assert.doesNotMatch(composer,/ReasoningSelect/)
 const catalog=read('../src/pages/extensions/PluginCatalog.tsx')
 assert.match(catalog,/choosable=catalog\.items\.filter\(item=>item\.installed\|\|installable\(item\)\)/)
 assert.doesNotMatch(catalog,/여기서 설치 불가|Not installable here/)
 const skills=read('../src/pages/extensions/SkillLibrary.tsx')
 assert.ok(skills.indexOf('<details')<skills.indexOf('skilllib.create.skill'),'skill create folded')
 const standard=read('../src/pages/extensions/StandardMarket.tsx')
 assert.ok(standard.indexOf('<details')<standard.indexOf('stdmarket.paste.a.marketplace.repository'),'address form folded')
 const ops=read('../src/pages/Operations.tsx')
 assert.doesNotMatch(ops,/key="features"|DOMINION_ADMIN_TOKEN/)
 assert.match(ops,/settingsTab==='advanced'&&<><FoldedPanel/)
 const models=read('../src/pages/Models.tsx')
 assert.match(read('../src/features/models/ProviderConnectionModal.tsx'),/models\.default\.model\.speed/)
 assert.doesNotMatch(models,/api\.replace\(\/\^https/)
})

// Consumer P1/P2: home without stat cards or cache metrics, memory
// without importance numbers or internal ids, chat settings checkboxes
// reduced to the display toggle (defaults fixed, orchestrator decides).
test('consumer P1 surfaces stay quiet',()=>{
 const home=read('../src/pages/Home.tsx')
 assert.doesNotMatch(home,/home\.card\.|cacheHitRate|model-usage|max-w-\[1200px\]/)
 assert.ok(home.indexOf('<details')<home.indexOf('<NativeAgentPanel'),'native panel folded')
 const memory=read('../src/pages/Memory.tsx')
 assert.doesNotMatch(memory,/importance\.toFixed|memory\.partitionKey|memory\.sessionId|supersededBy\}</)
 const settings=read('../src/components/ConversationSettings.tsx')
 assert.doesNotMatch(settings,/chat\.koreanReasoning|chat\.useThinking|chat\.useTools|chat\.autoLearn|feature-/)
 assert.match(settings,/chat\.showReasoning/)
})

// Front stage5: status colors go through semantic tokens only
// (status-success/danger/warning + surfaces), never raw Tailwind
// palette classes. Chat.tsx and StageHijPanels.tsx are excluded
// while parallel work owns them; drop the allowlist once they land.
test('status colors use semantic tokens, no raw palette classes',()=>{
 const allow=new Set(['pages/Chat.tsx','components/StageHijPanels.tsx'])
 const walk=(rel)=>readdirSync(resolve(dir,'../src',rel),{withFileTypes:true})
  .flatMap(entry=>entry.isDirectory()?walk(`${rel}${entry.name}/`)
   :/\.(tsx|ts)$/.test(entry.name)?[`${rel}${entry.name}`]:[])
 for(const file of walk('')){
  if(allow.has(file))continue
  assert.doesNotMatch(read(`../src/${file}`),
   /\b(?:rose|emerald|amber|red|green|yellow|orange|slate|stone|zinc|gray|neutral|blue|sky|teal|lime|pink|purple|violet|indigo|cyan)-\d{2,3}\b/,
   `${file}: raw palette class`)
 }
 const tokens=read('../src/design-system/tokens.css')
 for(const name of ['status-success','status-danger','status-warning',
  'status-success-surface','status-danger-surface','status-warning-surface'])
  assert.match(tokens,new RegExp(`--color-${name}:`),`token ${name}`)
})

// Front stage6: accessibility + small screens. The mobile sidebar is
// translated off-canvas, so it must also leave the tab order; fake
// tabs (role=tab with no tabpanel or arrow-key contract) are nav with
// aria-current; coarse pointers get 16px fields (no iOS focus zoom)
// and reduced motion is honored globally.
test('stage6 a11y and responsive guards',()=>{
 const shell=read('../src/components/WorkspaceShell.tsx')
 assert.match(shell,/max-\[519px\]:invisible/,'closed mobile sidebar out of tab order')
 assert.match(shell,/id="dominion-sidebar"/)
 const app=read('../src/App.tsx')
 assert.match(app,/aria-expanded=\{navOpen\} aria-controls="dominion-sidebar"/)
 const theme=read('../src/theme.css')
 assert.match(theme,/@media \(pointer:coarse\)/)
 assert.match(theme,/prefers-reduced-motion:reduce/)
 assert.match(theme,/summary:focus-visible/)
 for(const file of ['../src/pages/Memory.tsx','../src/pages/Models.tsx'])
  assert.doesNotMatch(read(file),/role="tab/,`${file}: no fake tabs`)
 const menu=read('../src/components/ContextMenu.tsx')
 assert.match(menu,/role="menu"/);assert.match(menu,/ArrowDown/);assert.match(menu,/Escape/)
 assert.match(read('../src/components/Primitives.tsx'),/size==='sm'\?'inline-flex min-h-9/)
 assert.doesNotMatch(read('../src/pages/Rooms.tsx'),/!h-7 !w-7|!h-7 !min-h-0/,'rooms composer targets >=36px')
})

// Front stage7: bundle/loading. The English pack, right-click menu and
// background tray stay out of the entry chunk; non-default tab panels in
// Models/Market/Operations load on first open; React is a stable vendor
// chunk so app rebuilds do not bust its cache.
test('stage7 lazy loading guards',()=>{
 const i18n=read('../src/i18n/index.ts')
 assert.doesNotMatch(i18n,/^import en from/m,'en pack not in entry')
 assert.match(i18n,/import\('\.\/en'\)/,'en pack lazy')
 const app=read('../src/App.tsx')
 assert.doesNotMatch(app,/^import \{ ?ContextMenu/m,'context menu not in entry')
 assert.match(app,/lazy\(\(\)=>import\('\.\/components\/ContextMenu'\)/)
 const shell=read('../src/components/WorkspaceShell.tsx')
 assert.doesNotMatch(shell,/^import \{BackgroundTray\}/m,'tray not in entry')
 assert.match(shell,/lazy\(\(\)=>import\('\.\/BackgroundTray'\)/)
 const models=read('../src/pages/Models.tsx')
 assert.doesNotMatch(models,/^import \{ModelExplorer\}/m)
 assert.match(models,/lazy\(\(\)=>import\('\.\.\/components\/ModelExplorer'\)/)
 const market=read('../src/pages/Market.tsx')
 assert.doesNotMatch(market,/^import \{SkillLibrary\}/m)
 assert.match(market,/lazy\(\(\)=>import\('\.\/extensions\/TrendFeed'\)/)
 const catalog=read('../src/pages/extensions/PluginCatalog.tsx')
 assert.doesNotMatch(catalog,/^import \{SdkExtensionsPanel\}/m)
 assert.match(catalog,/lazy\(\(\)=>import\('\.\/SdkExtensionsPanel'\)/)
 const ops=read('../src/pages/Operations.tsx')
 assert.doesNotMatch(ops,/^import \{RemoteWorkPanel\}/m)
 assert.match(ops,/lazy\(\(\)=>import\('\.\.\/components\/RemoteWorkPanel'\)/)
 assert.match(read('../vite.config.ts'),/vendor-react/,'stable react vendor chunk')
})

// Front stage8: i18n bypass cleanup. Converted components carry no
// hardcoded Korean and no locale string ternaries; their strings live
// in the uiExtra split pack with both locales (ko/en packs untouched
// while other work owns them).
test('stage8 i18n bypass guards',()=>{
 const pack=readUiExtraPack()
 const koKeys=[...pack.matchAll(/^  '([\w.]+)':/gm)].map(m=>m[1])
 assert.ok(koKeys.length>=80,'uiExtra ko+en keys present')
 assert.equal(new Set(koKeys).size*2,koKeys.length,'uiExtra ko/en key sets match')
 for(const file of ['../src/components/VoiceButton.tsx','../src/components/SpeakButton.tsx',
  '../src/components/ExecutionPermissions.tsx','../src/components/OAuthConnectionCard.tsx',
  '../src/pages/Home.tsx','../src/components/PendingApprovalsPanel.tsx',
  '../src/components/ReasoningSelect.tsx','../src/components/ModelPicker.tsx',
  '../src/pages/Agents.tsx','../src/components/RoomConflictSummary.tsx',
  '../src/components/ChatRichText.tsx']){
  const src=read(file)
  assert.doesNotMatch(src,/[\uAC00-\uD7A3]/,`${file}: no hardcoded Korean`)
  assert.doesNotMatch(src,/locale ?=== ?["']en["'] ?\?/,`${file}: no locale string ternary`)
  assert.match(src,/i18n\/uiExtra/,`${file}: uses uiExtra pack`)
 }
})

// Front stage9: next i18n bypass batch. Inline tr(ko,en) helpers and
// en?'...':'...' string ternaries moved into the uiExtra split pack.
// PluginAssistant keeps one Korean split marker that must match stored
// message text in both locales, so it is not in the hangul-free list.
test('stage9 i18n bypass guards',()=>{
 const pack=readUiExtraPack()
 const koKeys=[...pack.matchAll(/^  '([\w.]+)':/gm)].map(m=>m[1])
 assert.ok(koKeys.length>=500,'uiExtra ko+en keys present')
 assert.equal(new Set(koKeys).size*2,koKeys.length,'uiExtra ko/en key sets match')
 for(const file of ['../src/pages/memory/AlgorithmManager.tsx',
  '../src/pages/extensions/SdkPluginRegistry.tsx',
  '../src/components/ExecutionDecisionDetails.tsx',
  '../src/components/SdkSteering.tsx',
  '../src/pages/extensions/StandardMarket.tsx',
  '../src/components/JobWorkflowCard.tsx',
  '../src/pages/extensions/SkillLibrary.tsx',
  '../src/pages/extensions/McpPluginSettings.tsx',
  '../src/pages/extensions/PluginConfiguration.tsx',
  '../src/components/RunEventTimeline.tsx',
  '../src/components/ConversationSettings.tsx']){
  const src=read(file)
  assert.doesNotMatch(src,/[\uAC00-\uD7A3]/,`${file}: no hardcoded Korean`)
  assert.doesNotMatch(src,/\btr\(/,`${file}: no inline tr() helper`)
  assert.match(src,/i18n\/uiExtra/,`${file}: uses uiExtra pack`)
 }
 assert.match(read('../src/pages/extensions/PluginAssistant.tsx'),/i18n\/uiExtra/,'PluginAssistant uses uiExtra pack')
})

// Front stage10: largest remaining en-ternary/tr() files moved into
// the uiExtra split pack. SdkIntegrationPanel keeps en only for
// toLocaleString date formatting, not UI strings.
test('stage10 i18n bypass guards',()=>{
 const pack=readUiExtraPack()
 const koKeys=[...pack.matchAll(/^  '([\w.]+)':/gm)].map(m=>m[1])
 assert.ok(koKeys.length>=1600,'uiExtra ko+en keys present')
 assert.equal(new Set(koKeys).size*2,koKeys.length,'uiExtra ko/en key sets match')
 for(const file of ['../src/pages/extensions/SdkExtensionsPanel.tsx',
  '../src/components/TeamWorkflowPanel.tsx',
  '../src/components/RemoteWorkPanel.tsx',
  '../src/components/BackgroundTray.tsx',
  '../src/pages/extensions/PluginCatalog.tsx',
  '../src/components/ExecutionInsights.tsx',
  '../src/components/NativeAgentPanel.tsx',
  '../src/pages/extensions/SdkIntegrationPanel.tsx',
  '../src/pages/memory/SystemPromptPanel.tsx',
  '../src/components/RoomTeamLauncher.tsx']){
  const src=read(file)
  assert.doesNotMatch(src,/[\uAC00-\uD7A3]/,`${file}: no hardcoded Korean`)
  assert.doesNotMatch(src,/\btr\(/,`${file}: no inline tr() helper`)
  assert.match(src,/i18n\/uiExtra/,`${file}: uses uiExtra pack`)
 }
})

// Front stage11: remaining plain-Korean files moved into the uiExtra
// split pack with newly written English. HarnessPromptsPanel keeps
// server category values, Rooms keeps a user-intent matching regex,
// and Operations keeps the Korean language option label, so those
// three are only checked for pack usage.
test('stage11 i18n bypass guards',()=>{
 const pack=readUiExtraPack()
 const koKeys=[...pack.matchAll(/^  '([\w.]+)':/gm)].map(m=>m[1])
 assert.ok(koKeys.length>=2700,'uiExtra ko+en keys present')
 assert.equal(new Set(koKeys).size*2,koKeys.length,'uiExtra ko/en key sets match')
 for(const file of ['../src/components/DominionCloudAccount.tsx',
  '../src/pages/Models.tsx','../src/components/ModelExplorer.tsx',
  '../src/components/QuarantinePanel.tsx',
  '../src/pages/memory/LearningRecords.tsx',
  '../src/pages/memory/LearningReview.tsx',
  '../src/components/SessionProfilesPanel.tsx',
  '../src/components/CloudLinkPanel.tsx',
  '../src/components/OwnerProfile.tsx',
  '../src/components/CloudEmailLogin.tsx',
  '../src/pages/Market.tsx',
  '../src/components/ExtensionRuntimeControls.tsx',
  '../src/components/CloudAppConnections.tsx',
  '../src/pages/Memory.tsx',
  '../src/components/SearchConnectPanel.tsx',
  '../src/components/AppUpdatePanel.tsx',
  '../src/pages/Channels.tsx',
  '../src/components/CliAuthProgress.tsx',
  '../src/App.tsx',
  '../src/pages/agents/AgentEditorDialog.tsx',
  '../src/pages/chat/SessionUsage.tsx',
  '../src/pages/chat/LiveTurn.tsx',
  '../src/executionStatus.ts',
  '../src/toolPresentation.ts',
  '../src/features/models/providerPresets.ts']){
  const src=read(file)
  assert.doesNotMatch(src,/[\uAC00-\uD7A3]/,`${file}: no hardcoded Korean`)
  assert.match(src,/i18n\/uiExtra/,`${file}: uses uiExtra pack`)
 }
 for(const file of ['../src/pages/memory/HarnessPromptsPanel.tsx',
  '../src/pages/Operations.tsx','../src/pages/Rooms.tsx']){
  assert.match(read(file),/i18n\/uiExtra/,`${file}: uses uiExtra pack`)
 }
})

// Front stage12: dead props/components/exports removed with evidence
// (tsc --noUnusedLocals --noUnusedParameters + JSX call-site scan).
// Chat.tsx/StageHijPanels/i18n packs were dirty in parallel work and
// intentionally untouched, so their unused locals are not guarded here.
test('stage12 dead code guards',()=>{
 // Dead props: never passed at any call site, or accepted but ignored.
 assert.doesNotMatch(read('../src/pages/extensions/PluginCatalog.tsx'),/initialCategory|embedded\?:|kind\?:string/,'PluginCatalog dead props gone')
 assert.doesNotMatch(read('../src/pages/Channels.tsx'),/ChannelsPanel\(\{kind/,'ChannelsPanel kind prop gone')
 assert.doesNotMatch(read('../src/components/OwnerProfile.tsx'),/compact/,'OwnerProfileEditor compact prop gone')
 assert.doesNotMatch(read('../src/components/chat/ChatMessageView.tsx'),/active\?:boolean/,'ChatMessageView active prop gone')
 assert.doesNotMatch(read('../src/pages/Rooms.tsx'),/rosterToggle|latestJob|const modelName/,'Rooms dead locals gone')
 assert.doesNotMatch(read('../src/pages/Rooms.tsx'),/RoomConversation[^>]*switchMode/,'RoomConversation dead props not passed')
 // Dead fetch: Operations fetched agents/providers and never read them.
 assert.doesNotMatch(read('../src/pages/Operations.tsx'),/useRemote<Agent\[\]>\('\/api\/agents'/,'Operations dead agents fetch gone')
 // The one unused export is now actually used instead of a copied literal.
 const cloud=read('../src/components/DominionCloudAccount.tsx')
 assert.match(cloud,/nativeGoogleFlightKey/,'cloud flight key constant used')
 assert.doesNotMatch(cloud,/'dominion_cloud_google_native_flight'/,'cloud flight key literal not duplicated')
})

// Front stage13: copied UI patterns merged into shared components
// (Folded/SuccessNotice/ErrorText/SectionCard in components/UI.tsx).
// Dirty parallel files (Chat/StageHijPanels/TrendFeed) still carry
// their own copies and are intentionally not guarded here.
test('stage13 shared UI pattern guards',()=>{
 const ui=read('../src/components/UI.tsx')
 for(const name of ['Folded','SuccessNotice','ErrorText','SectionCard'])
  assert.match(ui,new RegExp(`export function ${name}\\b`),`UI exports ${name}`)
 for(const file of ['../src/pages/Rooms.tsx','../src/features/models/ProviderConnectionModal.tsx',
  '../src/pages/Operations.tsx','../src/pages/extensions/PluginCatalog.tsx',
  '../src/pages/extensions/SkillLibrary.tsx','../src/pages/extensions/StandardMarket.tsx']){
  const src=read(file)
  assert.match(src,/<Folded[ >]/,`${file}: uses Folded`)
  assert.doesNotMatch(src,/<summary className="cursor-pointer text-ui-tiny text-muted">/,`${file}: no copied folded summary`)
 }
 for(const file of ['../src/pages/Agents.tsx','../src/pages/Memory.tsx',
  '../src/pages/Channels.tsx','../src/pages/Operations.tsx','../src/pages/operations/Backup.tsx']){
  const src=read(file)
  assert.match(src,/<SuccessNotice>/,`${file}: uses SuccessNotice`)
  assert.doesNotMatch(src,/bg-status-success-surface p-3/,`${file}: no copied success banner`)
 }
 for(const file of ['../src/components/PendingApprovalsPanel.tsx',
  '../src/components/QuarantinePanel.tsx','../src/components/SearchConnectPanel.tsx',
  '../src/components/SessionProfilesPanel.tsx']){
  const src=read(file)
  assert.match(src,/<ErrorText>/,`${file}: uses ErrorText`)
  assert.doesNotMatch(src,/className="mb-2 text-ui-xs text-status-danger"/,`${file}: no copied error line`)
 }
 for(const file of ['../src/components/QuarantinePanel.tsx',
  '../src/components/SearchConnectPanel.tsx','../src/components/SessionProfilesPanel.tsx']){
  assert.match(read(file),/<SectionCard>/,`${file}: uses SectionCard`)
 }
})

// Front stage14: large files split into components. Rooms (611),
// Channels (375) and BackgroundTray (390) shed their sub-components /
// job helpers; the parents stay under the ratchet line budget and the
// extracted pieces are the ones actually imported.
test('stage14 large file split guards',()=>{
 const rooms=read('../src/pages/Rooms.tsx')
 assert.ok(rooms.split('\n').length<450,'Rooms parent under 450 lines')
 assert.match(rooms,/from '\.\/rooms\/RoomSettings'/,'Rooms imports RoomSettings')
 assert.match(rooms,/from '\.\/rooms\/RoomTranscript'/,'Rooms imports RoomTranscript')
 assert.match(read('../src/pages/rooms/RoomSettings.tsx'),/export function RoomSettings\b/)
 assert.match(read('../src/pages/rooms/RoomSettings.tsx'),/export function RoomModelPicker\b/)
 assert.match(read('../src/pages/rooms/RoomTranscript.tsx'),/export function TranscriptMessage\b/)
 assert.match(read('../src/pages/rooms/RoomTranscript.tsx'),/export function RoomActivity\b/)
 const channels=read('../src/pages/Channels.tsx')
 assert.ok(channels.split('\n').length<220,'Channels parent under 220 lines')
 assert.match(channels,/from '\.\/channels\/ChannelPanels'/,'Channels imports ChannelPanels')
 assert.match(read('../src/pages/channels/ChannelPanels.tsx'),/export function ChannelCard\b/)
 assert.match(read('../src/pages/channels/ChannelPanels.tsx'),/export function ChannelEditor\b/)
 const tray=read('../src/components/BackgroundTray.tsx')
 assert.ok(tray.split('\n').length<330,'BackgroundTray parent under 330 lines')
 assert.match(tray,/from '\.\/backgroundTrayJobs'/,'tray imports job helpers')
 assert.match(read('../src/components/backgroundTrayJobs.ts'),/export const rank\b/)
})

// Front stage15: Models (469) and ModelExplorer (426) shed their catalog
// sections / registered list and shared types / installed view; parents
// stay under budget and extracted pieces are actually imported.
test('stage15 large file split guards',()=>{
 const models=read('../src/pages/Models.tsx')
 assert.ok(models.split('\n').length<460,'Models parent under 460 lines')
 assert.match(models,/from '..\/features\/models\/modelHubSections'/,'Models imports hub sections')
 const sections=read('../src/features/models/modelHubSections.tsx')
 for(const name of ['Segmented','FreeCatalogSections','BrowseCatalogSection','RegisteredProviders'])
  assert.match(sections,new RegExp(`export function ${name}\\b`),`sections export ${name}`)
 const explorer=read('../src/components/ModelExplorer.tsx')
 assert.ok(explorer.split('\n').length<400,'ModelExplorer parent under 400 lines')
 assert.match(explorer,/from '.\/modelExplorerShared'/,'explorer imports shared')
 assert.match(explorer,/from '.\/modelExplorerViews'/,'explorer imports views')
 assert.match(read('../src/components/modelExplorerViews.tsx'),/export function InstalledModelsView\b/)
 assert.match(read('../src/components/modelExplorerShared.ts'),/export type Runtime\b/)
 assert.match(read('../src/components/modelExplorerShared.ts'),/export const readPendingLaunch\b/)
})

// Front stage16: Models (445) sheds the provider connection modal and
// ModelExplorer (380) sheds the import view; copied stat tiles merge into
// the shared StatCard. Parents stay under budget, pieces actually imported.
test('stage16 large file split guards',()=>{
 const models=read('../src/pages/Models.tsx')
 assert.ok(models.split('\n').length<410,'Models parent under 410 lines')
 assert.match(models,/from '..\/features\/models\/ProviderConnectionModal'/,'Models imports modal')
 assert.match(read('../src/features/models/ProviderConnectionModal.tsx'),/export function ProviderConnectionModal\b/)
 const explorer=read('../src/components/ModelExplorer.tsx')
 assert.ok(explorer.split('\n').length<350,'ModelExplorer parent under 350 lines')
 assert.match(explorer,/<ImportModelsView\b/,'explorer renders import view')
 assert.match(read('../src/components/modelExplorerViews.tsx'),/export function ImportModelsView\b/)
 assert.match(read('../src/components/UI.tsx'),/export function StatCard\b/)
 assert.ok((read('../src/components/modelExplorerSearch.tsx').match(/<StatCard\b/g)||[]).length>=1,'search view uses StatCard for stat tiles')
 assert.doesNotMatch(explorer,/rounded-xl border border-divider bg-surface p-3"><div className="text-ui-micro/,'copied stat tile gone')
})

// Front stage17: Models (391) sheds the OAuth/account-auth section and
// ModelExplorer (335) sheds the search list + detail view. Parents stay
// under budget and extracted pieces are actually imported/rendered.
test('stage17 large file split guards',()=>{
 const models=read('../src/pages/Models.tsx')
 assert.ok(models.split('\n').length<370,'Models parent under 370 lines')
 assert.match(models,/from '..\/features\/models\/OAuthSection'/,'Models imports OAuthSection')
 assert.match(models,/<OAuthSection\b/,'Models renders OAuthSection')
 assert.match(read('../src/features/models/OAuthSection.tsx'),/export function OAuthSection\b/)
 const explorer=read('../src/components/ModelExplorer.tsx')
 assert.ok(explorer.split('\n').length<300,'ModelExplorer parent under 300 lines')
 assert.match(explorer,/from '.\/modelExplorerSearch'/,'explorer imports search view')
 assert.match(explorer,/<SearchModelsView\b/,'explorer renders search view')
 assert.match(read('../src/components/modelExplorerSearch.tsx'),/export function SearchModelsView\b/)
})

// Front stage18: SdkExtensionsPanel (310) sheds its grant/history/package/
// task subpanels and RemoteWorkPanel (282) sheds PatchReview; copied
// details/summary blocks merge into the shared Folded. Parents stay under
// budget and extracted pieces are actually imported/rendered.
test('stage18 large file split guards',()=>{
 const sdk=read('../src/pages/extensions/SdkExtensionsPanel.tsx')
 assert.ok(sdk.split('\n').length<90,'SdkExtensionsPanel parent under 90 lines')
 assert.match(sdk,/from '.\/sdkExtensionsParts'/,'sdk imports parts')
 for(const name of ['GrantPanel','AppRunHistory','ManagedPackage','TaskRequests']){
  assert.match(sdk,new RegExp(`<${name}\\b`),`sdk renders ${name}`)
  assert.match(read('../src/pages/extensions/sdkExtensionsParts.tsx'),new RegExp(`export function ${name}\\b`),`parts export ${name}`)
 }
 const remote=read('../src/components/RemoteWorkPanel.tsx')
 assert.ok(remote.split('\n').length<240,'RemoteWorkPanel parent under 240 lines')
 assert.match(remote,/from '.\/remoteWorkPatch'/,'remote imports patch review')
 assert.match(remote,/<PatchReview\b/,'remote renders PatchReview')
 assert.match(read('../src/components/remoteWorkPatch.tsx'),/export function PatchReview\b/)
 for(const file of ['../src/pages/Home.tsx','../src/components/NativeAgentPanel.tsx','../src/components/PendingApprovalsPanel.tsx','../src/pages/extensions/SdkIntegrationPanel.tsx','../src/pages/memory/HarnessPromptsPanel.tsx','../src/pages/agents/AgentEditorDialog.tsx','../src/pages/Memory.tsx','../src/components/RemoteWorkPanel.tsx']){
  const src=read(file)
  assert.doesNotMatch(src,/<details\b/,`${file} copied details gone`)
  assert.match(src,/<Folded\b/,`${file} uses Folded`)
 }
})

// Front stage19: Rooms (387) sheds sidebar + welcome screen and Models
// (347) sheds hub header + mine section. Parents stay under budget and
// extracted pieces are actually imported/rendered.
test('stage19 large file split guards',()=>{
 const rooms=read('../src/pages/Rooms.tsx')
 assert.ok(rooms.split('\n').length<395,'Rooms parent under 395 lines')
 assert.match(rooms,/from '.\/rooms\/RoomList'/,'Rooms imports RoomList')
 for(const name of ['RoomSidebar','RoomWelcome']){
  assert.match(rooms,new RegExp(`<${name}\\b`),`Rooms renders ${name}`)
  assert.match(read('../src/pages/rooms/RoomList.tsx'),new RegExp(`export function ${name}\\b`),`RoomList exports ${name}`)
 }
 const models=read('../src/pages/Models.tsx')
 assert.ok(models.split('\n').length<345,'Models parent under 345 lines')
 assert.match(models,/from '..\/features\/models\/modelHubHeader'/,'Models imports hub header')
 for(const name of ['ModelHubHeader','MineSection']){
  assert.match(models,new RegExp(`<${name}\\b`),`Models renders ${name}`)
  assert.match(read('../src/features/models/modelHubHeader.tsx'),new RegExp(`export function ${name}\\b`),`hub header exports ${name}`)
 }
})

// Front stage20: consumer violations folded away — system-tab panels and
// the admin token sit behind folds, the execution list shows no agent ids
// or token counts, the native panel has no model picker (automatic), and
// remote-task developer inputs (worker/capability/verify) are folded.
test('stage20 consumer fold guards',()=>{
 const ops=read('../src/pages/Operations.tsx')
 assert.match(ops,/FoldedPanel label=\{tx\('srchconn\.connect\.fast\.search/)
 assert.match(ops,/FoldedPanel label=\{tx\('sessprof\.authentication\.sessions/)
 assert.match(ops,/FoldedPanel label=\{tx\('quarantine\.review\.quarantined/)
 assert.doesNotMatch(ops,/<QuarantinePanel\/><SessionProfilesPanel\/>/)
 assert.match(ops,/Folded className="mt-3" label=\{t\('ops\.adminToken'\)\}/)
 assert.doesNotMatch(ops,/execution\.agentId|ops\.toolTokens/)
 const native=read('../src/components/NativeAgentPanel.tsx')
 assert.doesNotMatch(native,/nativeagent\.ai\.model|setProviderId/)
 const remote=read('../src/components/RemoteWorkPanel.tsx')
 assert.match(remote,/Folded label=\{tx\('common\.more'\)\}/)
 const catalog=read('../src/pages/extensions/PluginCatalog.tsx')
 assert.doesNotMatch(catalog,/<select/)
 assert.match(catalog,/<SelectInput aria-label=\{tx\('plugcat\.plugin\.category/)
})

// Front stage21: token accounting and the per-call ledger fold behind
// details in the execution record, the native run card shows no round or
// token numbers and no SDK wording, and the provider dialog keeps the
// server address inside its details fold with no localhost placeholder.
test('stage21 consumer number guards',()=>{
 const exec=read('../src/components/ExecutionInsights.tsx')
 assert.match(exec,/Folded className="mt-3 min-w-0 rounded-lg[^>]*label=\{tx\('execinsight\.model\.token\.accounting/)
 assert.match(exec,/Folded className="mt-3 border-t[^>]*label=\{tx\('execinsight\.model\.call\.ledger/)
 const native=read('../src/components/NativeAgentPanel.tsx')
 assert.doesNotMatch(native,/checkpoint\?\.rounds|token\.usage\.545c3d|cargo test/)
 const modal=read('../src/features/models/ProviderConnectionModal.tsx')
 assert.doesNotMatch(modal,/127\.0\.0\.1/)
 const foldAt=modal.indexOf("tx('models.details.744c6c')")
 const urlAt=modal.indexOf("t('models.dlg.serverUrl')")
 assert.ok(foldAt>=0&&urlAt>foldAt,'server address sits inside the details fold')
 assert.doesNotMatch(read('../src/i18n/uiExtraKo2.ts'),/기존 개발자 실행 기록/)
 assert.doesNotMatch(read('../src/i18n/uiExtraEn2.ts'),/Previous SDK runs/)
})

// Front stage22: MCP developer connection fields fold behind connection
// details, room prompt/activity show no char/token/tool/turn counts, the
// system prompt editor shows no token estimates (length only near the
// limit), and SDK panels show no model/token numbers or raw plugin ids.
test('stage22 consumer fold and number guards',()=>{
 const mcp=read('../src/pages/extensions/McpPluginSettings.tsx')
 assert.match(mcp,/Folded label=\{tx\('plugcat\.connection\.details/)
 const foldAt=mcp.indexOf("plugcat.connection.details")
 for(const key of ['mcpplug.connection.method','mcpplug.executable','mcpplug.access.token'])
  assert.ok(mcp.indexOf(key)>foldAt,`${key} inside fold`)
 const rooms=read('../src/pages/Rooms.tsx')
 assert.doesNotMatch(rooms,/systemPromptStats|roomspg\.v0\.chars/)
 const transcript=read('../src/pages/rooms/RoomTranscript.tsx')
 assert.doesNotMatch(transcript,/rooms\.turns|rooms\.executionButton|rooms\.learningJobs/)
 const sys=read('../src/pages/memory/SystemPromptPanel.tsx')
 assert.doesNotMatch(sys,/preview\.(systemTokensEstimated|contextTokensEstimated|contextChars)/)
 assert.match(sys,/fullDraft\.length>28800/)
 const sdk=read('../src/pages/extensions/sdkExtensionsParts.tsx')
 assert.doesNotMatch(sdk,/tokenBudget\} tokens|\{r\.model\} ·/)
 const registry=read('../src/pages/extensions/SdkPluginRegistry.tsx')
 assert.doesNotMatch(registry,/ID: \{secret\.plugin\.id\}|\{p\.id\} ·/)
})


// Front stage23: SDK run/app lists and detail show no raw ids, execution
// ids, model/tool call counts or remaining-count numbers; shared files show
// no byte size or SHA-256; harness instruction list/detail show no raw id
// or location; algorithm cards show no stat numbers or raw parameter JSON;
// operations timeline header shows no execution count.
test('stage23 consumer id and number guards',()=>{
 const integ=read('../src/pages/extensions/SdkIntegrationPanel.tsx')
 assert.doesNotMatch(integ,/ID: \{current\.id\}|checkpoint\?\.rounds|checkpoint\?\.toolCalls|group\.runs\.length|filtered\.length-limit/)
 assert.doesNotMatch(integ,/group\.kind\+' \/ '\+group\.id|item\.source\.id/)
 const parts=read('../src/pages/extensions/sdkExtensionsParts.tsx')
 assert.doesNotMatch(parts,/SHA-256: \{pkg|a\.bytes|' · exit '|MiB/)
 assert.match(parts,/Folded label=\{tx\('common\.more'\)\}/)
 const panel=read('../src/pages/extensions/SdkExtensionsPanel.tsx')
 assert.doesNotMatch(panel,/\{app\.id\} · \{app\.manifest\.version\}/)
 const harness=read('../src/pages/memory/HarnessPromptsPanel.tsx')
 assert.doesNotMatch(harness,/\{item\.id\}<\/small>|\{current\.id\} ·|current\.location/)
 const algo=read('../src/pages/memory/AlgorithmManager.tsx')
 assert.doesNotMatch(algo,/observedRate|algo\.parameters\.10b1fd|JSON\.stringify\(r\.parameters/)
 const ops=read('../src/pages/Operations.tsx')
 assert.doesNotMatch(ops,/ops\.executionCount/)
})

// Front stage24: job/team/remote/approval surfaces show no raw execution,
// account, job, worker or agent ids, no patch hash, no raw receipt JSON and
// no count numbers in headers.
test('stage24 consumer id and number guards',()=>{
 const job=read('../src/components/JobWorkflowCard.tsx')
 assert.doesNotMatch(job,/Execution: \{executionId\}/)
 const oauth=read('../src/components/OAuthConnectionCard.tsx')
 assert.doesNotMatch(oauth,/accountId/)
 const approvals=read('../src/components/PendingApprovalsPanel.tsx')
 assert.doesNotMatch(approvals,/<span className="text-ui-xs text-muted">\{pending\.value\.length\}<\/span>/)
 const remote=read('../src/components/RemoteWorkPanel.tsx')
 assert.doesNotMatch(remote,/jobs\.value\.length\)\}<\/strong>|job\.instruction\|\|job\.id|\{selectedJob\.id\}<\/strong>|selectedJob\.workerId/)
 const team=read('../src/components/TeamWorkflowPanel.tsx')
 assert.doesNotMatch(team,/frozen\.patch|technical\.receipt|technical\.job\.id|JSON\.stringify\(job\.result|goal\|\|team\.id|report\.stepId|external\.receipt|continued\.from/)
})

// Front stage25: model explorer, autonomous work, execution decisions and
// session usage show no raw ids, revision/count numbers or token breakdowns.
test('stage25 consumer id and number guards',()=>{
 const explorer=read('../src/components/ModelExplorer.tsx')
 assert.doesNotMatch(explorer,/installed\.length\}<\/span>|pendingEngineLaunch\.id\}|pendingLaunch\.repo|pendingLaunch\.optionId/)
 const native=read('../src/components/NativeAgentPanel.tsx')
 assert.doesNotMatch(native,/history\.length\)\}<\/span>|item\.instruction\|\|item\.id/)
 assert.match(native,/Folded[^>]*common\.more/)
 const decisions=read('../src/components/ExecutionDecisionDetails.tsx')
 assert.doesNotMatch(decisions,/policyRevision|completedOperationIds|pendingOperationIds|recorded\.adaptations|c\.strategyId|dependsOn/)
 const usage=read('../src/pages/chat/SessionUsage.tsx')
 assert.doesNotMatch(usage,/sessuse\.v0\.model\.calls|sessuse\.cache\.hit\.rate/)
 const token=read('../src/components/TokenUsage.tsx')
 assert.doesNotMatch(token,/cachedPromptTokens|cacheHit|detail/)
})

// Front stage26: run timeline, execution insights, approvals and team
// surfaces show no raw agent/task/external ids, sequence/count numbers or
// token breakdown grids.
test('stage26 consumer id and number guards',()=>{
 const timeline=read('../src/components/RunEventTimeline.tsx')
 assert.doesNotMatch(timeline,/rows\.length>0\?'\(|#\{event\.seq\}|runRef\.agentId|runRef\.taskId|runRef\.externalRunId|runRef\.lifecycle/)
 const insights=read('../src/components/ExecutionInsights.tsx')
 assert.doesNotMatch(insights,/firstPrompt|schemaCount|cachePercent|primaryTokens|auxiliaryObservedTokens|provider\.calls\.measured|completedCallIndex/)
 const approvals=read('../src/components/PendingApprovalsPanel.tsx')
 assert.doesNotMatch(approvals,/runId:item\.runId|sessionId:item\.sessionId/)
 const team=read('../src/components/TeamWorkflowPanel.tsx')
 assert.doesNotMatch(team,/prompt\|\|job\.id|:step\.id/)
})

// Front stage27: channels, plugin contents, live reasoning, remote workers,
// engine/license/golden panels and model hub show no count numbers, raw
// surface/case ids or per-minute/recognized tallies.
test('stage27 consumer id and number guards',()=>{
 const channels=read('../src/pages/Channels.tsx')
 assert.doesNotMatch(channels,/conn\.platforms|registry\.value\.length\}<\/strong>/)
 const catalog=read('../src/pages/extensions/PluginCatalog.tsx')
 assert.doesNotMatch(catalog,/group\.items\.length\}<\/h3>|surface\.id/)
 const live=read('../src/pages/chat/LiveTurn.tsx')
 assert.doesNotMatch(live,/thought\.length\.toLocaleString/)
 const remote=read('../src/components/RemoteWorkPanel.tsx')
 assert.doesNotMatch(remote,/registered\.workers\.4fd1ab'\} \(\{workers\.value\.length\}\)/)
 const stage=read('../src/components/StageHijPanels.tsx')
 assert.doesNotMatch(stage,/recommendBasis',\{count|license\.title',\{count|item\.caseId\}<\/strong>|stage\.golden\.caseLine/)
 const header=read('../src/features/models/modelHubHeader.tsx')
 assert.doesNotMatch(header,/item\.count|visibleProviders\.length|visiblePresets\.length/)
 const sections=read('../src/features/models/modelHubSections.tsx')
 assert.doesNotMatch(sections,/registeredList',\{count|models\.perMinute|recognized',\{count/)
})

// Front stage28: cloud devices, model picker/explorer, memory, bulk agents,
// channel routing and room settings show no device ids, sync versions or
// count numbers (downloads, likes, selected, roster, remaining).
test('stage28 consumer id and number guards',()=>{
 const cloud=read('../src/components/CloudLinkPanel.tsx')
 assert.doesNotMatch(cloud,/device_id\.slice|status\.last_version|result\.version|devices\.filter\(device=>device\.online\)\.length|device\.models\.length/)
 const picker=read('../src/components/ModelPicker.tsx')
 assert.doesNotMatch(picker,/picker\.count/)
 const explorer=read('../src/components/modelExplorerSearch.tsx')
 assert.doesNotMatch(explorer,/compactNumber|resultCount',\{count|ui\.browse',\{count|models\.more',\{count|ui\.formats',\{count|quantCount|\{detail\.id\}<\/div>/)
 const memory=read('../src/pages/Memory.tsx')
 assert.doesNotMatch(memory,/memory\.count',\{count|memory\.showMore',\{count/)
 const bulk=read('../src/pages/agents/BulkModelPanel.tsx')
 assert.doesNotMatch(bulk,/agents\.selectedCount/)
 const channels=read('../src/pages/channels/ChannelPanels.tsx')
 assert.doesNotMatch(channels,/conn\.dlg\.roomOption',\{name:room\.name,count/)
 const rooms=read('../src/pages/rooms/RoomSettings.tsx')
 assert.doesNotMatch(rooms,/rooms\.rosterCount|rooms\.modelsSelected|modelsShareOne',\{count/)
})

// Front stage29: chat reasoning/activity, model hub, standard market, trends,
// sdk apps, backup, learning, harness, remote patch and team reports show
// no count numbers, versions, stars/likes, byte sizes or patch hashes.
test('stage29 consumer id and number guards',()=>{
 const chat=read('../src/components/chat/ChatMessageView.tsx')
 assert.doesNotMatch(chat,/reasoningProcess',\{count/)
 const insights=read('../src/components/ExecutionInsights.tsx')
 assert.doesNotMatch(insights,/activitySummary',\{count/)
 const sections=read('../src/features/models/modelHubSections.tsx')
 assert.doesNotMatch(sections,/freeCheck\.(free|unknown|paid|failed)',\{count|catalog\.modelCount|show\.more\.providers\.v0\.remaining\.268bc1',\{v0/)
 const market=read('../src/pages/extensions/StandardMarket.tsx')
 assert.doesNotMatch(market,/visible\.length\} \/ \{manifest\.plugins\.length|v\{entry\.version\}|installed\.plugins\.cbfb64'\)\} \{installed\}/)
 const trends=read('../src/pages/extensions/TrendFeed.tsx')
 assert.doesNotMatch(trends,/item\.stars|item\.likes|showing |전체 '\)\+items\.length/)
 const sdk=read('../src/pages/extensions/SdkExtensionsPanel.tsx')
 assert.doesNotMatch(sdk,/sdkext\.enabled\.df174a'\)\} \{apps|sdkext\.registered\.a844fc'\)\} \{apps/)
 const backup=read('../src/pages/operations/Backup.tsx')
 assert.doesNotMatch(backup,/backup\.activeVersion|backup\.previousKeys|backups\.value\.length\} FILES|keysRotated', \{|secretRotated', \{/)
 const learning=read('../src/pages/memory/LearningReview.tsx')
 assert.doesNotMatch(learning,/source\.trajectories/)
 const harness=read('../src/pages/memory/HarnessPromptsPanel.tsx')
 assert.doesNotMatch(harness,/12\.000\.characters/)
 const patch=read('../src/components/remoteWorkPatch.tsx')
 assert.doesNotMatch(patch,/manifest\.patchBytes|manifest\.patchSha256|manifest\.baseCommit/)
 const team=read('../src/components/TeamWorkflowPanel.tsx')
 assert.doesNotMatch(team,/show\.all\.v0\.reports\.df8119', \{v0|\{review\.count\}/)
})

// Front stage30: learning review/records and stage panels show no
// promotion/success rates, attempt counts, raw record JSON, inbox or
// approval-health stat grids, pending counts, or install versions.
test('stage30 consumer id and number guards',()=>{
 const review=read('../src/pages/memory/LearningReview.tsx')
 assert.doesNotMatch(review,/promotionRate|percent\(|approve\.v0\.selected|activated\.v0|rejected\.v0|lengthReductionRatio.*v0|loop\} \$\{count\}/)
 const records=read('../src/pages/memory/LearningRecords.tsx')
 assert.doesNotMatch(records,/JSON\.stringify\(row\.raw|occurrences|evidenceMessageIds|baselineSuccess|successes|str\(rec\.id\)\|\|tx/)
 const panels=read('../src/components/StageHijPanels.tsx')
 assert.doesNotMatch(panels,/stage\.inbox\.(queued|ticks|silent|modelCalls)|stage\.health\.(denyRate|median|window|approvedDenied|expiredCancelled)|record\.version|previousInfo|projection\.pending',\s*\{count/)
})

// Front stage31: execution decisions show no raw JSON or id fallbacks;
// approvals, tray, room team, steering, cloud apps and channels show no
// count numbers, revision/byte tallies, expiry timestamps or room caps.
test('stage31 consumer id and number guards',()=>{
 const exec=read('../src/components/ExecutionDecisionDetails.tsx')
 assert.doesNotMatch(exec,/JSON\.stringify|raw\(|s\.text\|\|s\.title\|\|s\.id|s\.name\|\|s\.id|h\.claim\|\|h\.id|c\.path\|\|c\.tool/)
 const approvals=read('../src/components/PendingApprovalsPanel.tsx')
 assert.doesNotMatch(approvals,/approval\.batchDone',\{count|approval\.batchApprove',\{count|ops\.approvals\.more',\{count/)
 const tray=read('../src/components/BackgroundTray.tsx')
 assert.doesNotMatch(tray,/allow\.v0\.routine|v0\.more\.approvals|v0\.more\.tasks/)
 const app=read('../src/App.tsx')
 assert.doesNotMatch(app,/v0\.awaiting\.approval/)
 const team=read('../src/components/RoomTeamLauncher.tsx')
 assert.doesNotMatch(team,/v0\.members/)
 const steer=read('../src/components/SdkSteering.tsx')
 assert.doesNotMatch(steer,/#\{d\.revision\}|result\.revision|\{bytes\}\/4000|steering\|\|\[\]\)\.length\}\/8/)
 const cloud=read('../src/components/CloudAppConnections.tsx')
 assert.doesNotMatch(cloud,/expires_at\*1000\)\.toLocaleString/)
 const channels=read('../src/pages/channels/ChannelPanels.tsx')
 assert.doesNotMatch(channels,/maxParticipants',\{count/)
})

// Front stage32: team, relay/golden panels, channels, MCP settings and
// rooms show no missing/outbox/golden/filter/tool/member/activity/
// learning/memory count numbers.
test('stage32 consumer id and number guards',()=>{
 const team=read('../src/components/TeamWorkflowPanel.tsx')
 assert.doesNotMatch(team,/missing\.length\}/)
 const panels=read('../src/components/StageHijPanels.tsx')
 assert.doesNotMatch(panels,/stage\.relay\.outbox',\{count|stage\.golden\.summary|stage\.golden\.summaryDetail/)
 const channels=read('../src/pages/Channels.tsx')
 assert.doesNotMatch(channels,/\{filtered\.length\} \/ \{registry\.value\.length\}/)
 const mcp=read('../src/pages/extensions/McpPluginSettings.tsx')
 assert.doesNotMatch(mcp,/connected\.tools.*\.length/)
 const rooms=read('../src/pages/Rooms.tsx')
 assert.doesNotMatch(rooms,/rooms\.responders',\{count|feed\.jobs\.length>0&&' '\+|rooms\.learning\} \$\{learningActive\}|rooms\.memory',\{count/)
 const list=read('../src/pages/rooms/RoomList.tsx')
 assert.doesNotMatch(list,/agentIds\?\.\ length|agentIds\?\.length/)
})

// Front stage33: inbox/engine/golden panels, agents bulk notices, chat
// commands, token usage and quarantine show no count/byte/hash numbers.
test('stage33 consumer id and number guards',()=>{
 const panels=read('../src/components/StageHijPanels.tsx')
 assert.doesNotMatch(panels,/timersConverted',\{count|inbox\.more',\{count|engine\.totalRam|engine\.placement|golden\.minTrials|golden\.budget|stage\.items',\{count:group\.count/)
 const agents=read('../src/pages/Agents.tsx')
 assert.doesNotMatch(agents,/agents\.bulkDone|agents\.bulkSkipped|agents\.bulkRooms/)
 const chat=read('../src/pages/Chat.tsx')
 assert.doesNotMatch(chat,/chat\.cmd\.status|chat\.cmd\.tools|chat\.tool\.webResearch/)
 const usage=read('../src/components/TokenUsage.tsx')
 assert.doesNotMatch(usage,/totalTokens\.toLocaleString|usage\.tokens/)
 const quarantine=read('../src/components/QuarantinePanel.tsx')
 assert.doesNotMatch(quarantine,/awaiting\.review\.5e8d99|hashPrefix\}/)
})

// Front stage34: model screens show no imported-key counts, installed
// file sizes/paths, runner paths/versions, download byte totals, memory
// numbers, shard counts, free-catalog timestamps or provider base URLs.
test('stage34 consumer id and number guards',()=>{
 const models=read('../src/pages/Models.tsx')
 assert.doesNotMatch(models,/imported\.v0\.api\.keys/)
 const views=read('../src/components/modelExplorerViews.tsx')
 assert.doesNotMatch(views,/fmt\(m\.bytes\)|shorten\(m\.externalPath|item\.path|runtime\.version|percent\+'%'/)
 const search=read('../src/components/modelExplorerSearch.tsx')
 assert.doesNotMatch(search,/smallestFile|selectedFile|minDownload|selectedSize|ui\.availableMemory|ui\.totalMemory|ui\.estimatedNeed|ui\.gpuFree|shardFiles|fmt\(o\.bytes\)|fmt\(option\.bytes\)|fmt\(selectedJob/)
 const hub=read('../src/features/models/modelHubSections.tsx')
 assert.doesNotMatch(hub,/freeCheck\.updated|p\.baseUrl/)
})

// Front stage35: persona import, backup, SDK, algorithm, remote and
// stage panels show no counts, sizes, timestamps, raw JSON dumps or
// golden trial numbers; approval arguments sit behind a fold.
test('stage35 consumer id and number guards',()=>{
 const persona=read('../src/pages/agents/PersonaImportDialog.tsx')
 assert.doesNotMatch(persona,/persona\.found|persona\.apply', \{|sourceProfile\+': '/)
 const backup=read('../src/pages/operations/Backup.tsx')
 assert.doesNotMatch(backup,/formatBytes|backup\.modifiedAt|ops\.backup\.created/)
 const registry=read('../src/pages/extensions/SdkPluginRegistry.tsx')
 assert.doesNotMatch(registry,/last\.authenticated|lastSeenAt\?new Date/)
 const parts=read('../src/pages/extensions/sdkExtensionsParts.tsx')
 assert.doesNotMatch(parts,/latest\.40\.requests|row\.createdAt/)
 const integration=read('../src/pages/extensions/SdkIntegrationPanel.tsx')
 assert.doesNotMatch(integration,/recorded\.runs|item\.source\?\.kind|time\(item\./)
 const algo=read('../src/pages/memory/AlgorithmManager.tsx')
 assert.doesNotMatch(algo,/current\.generatedAt|totalDimensions|activeValue|winnerValue|previous\.evaluations|JSON\.stringify\(r\.dimensions/)
 const remote=read('../src/components/RemoteWorkPanel.tsx')
 assert.doesNotMatch(remote,/last\.seen|remotework\.created|JSON\.stringify\(selectedJob\.workerReport/)
 const stage=read('../src/components/StageHijPanels.tsx')
 assert.doesNotMatch(stage,/golden\.reportLine|golden\.ranAt|epochText\(item\.createdAt\)/)
})

// Front stage36: home, operations, job cards, plugin assistant, learning
// records, memory evidence and room activity show no approval counts,
// timestamps or raw attachment IDs; approval args sit behind a fold.
test('stage36 consumer id and number guards',()=>{
 const home=read('../src/pages/Home.tsx')
 assert.doesNotMatch(home,/dashboard\.pendingApprovals|formatDateTime\(job\.createdAt\)/)
 const ops=read('../src/pages/Operations.tsx')
 assert.doesNotMatch(ops,/formatDateTime\(execution\.startedAt\)|formatDateTime\(a\.created/)
 const card=read('../src/components/JobWorkflowCard.tsx')
 assert.doesNotMatch(card,/formatDateTime\(job\.createdAt\)/)
 const assistant=read('../src/pages/extensions/PluginAssistant.tsx')
 assert.match(assistant,/Folded[^>]*stage35\.details/)
 const records=read('../src/pages/memory/LearningRecords.tsx')
 assert.doesNotMatch(records,/last\.seen|recorded\.at|last\.observed|rolled\.back\.at/)
 const memory=read('../src/pages/Memory.tsx')
 assert.doesNotMatch(memory,/displayTime|attachmentName\|\|id/)
 const transcript=read('../src/pages/rooms/RoomTranscript.tsx')
 assert.doesNotMatch(transcript,/stamp\(job\.createdAt\)/)
})

// Front stage37: model search shows no file-format chips/badges, updated
// dates, architecture/license lines or GPU labels; plugin admin shows no
// host version. Consumers pick a model, not a file format.
test('stage37 consumer id and number guards',()=>{
 const search=read('../src/components/modelExplorerSearch.tsx')
 assert.doesNotMatch(search,/updatedLabel\(|'GGUF'|'MLX'|detail\.architecture|detail\.license|formatsAvailable|quantOptions|GPU: \{gpuKind|o\.format\.toUpperCase\(\)<\/span>/)
 const catalog=read('../src/pages/extensions/PluginCatalog.tsx')
 assert.doesNotMatch(catalog,/\{host\.value\.version\}/)
})
