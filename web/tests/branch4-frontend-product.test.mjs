import {test} from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'

const dir=fileURLToPath(new URL('../',import.meta.url))
const source=path=>readFileSync(dir+path,'utf8')

test('slash inference toggle updates the actual persisted setting, not a visual flag',()=>{
 const chat=source('src/pages/Chat.tsx')
 assert.match(chat,/if\(name==='think'\)/)
 assert.match(chat,/setThinkingEnabled\(enabled\)/)
 assert.match(chat,/setReasoningEffort\('none'\)/)
 assert.match(chat,/if\(!enabled&&!canDisableThinking\)/)
 assert.doesNotMatch(chat,/\bsetThinking\(enabled\)/)
})

test('slash skills route and extensions tabs deep-link their correct destination',()=>{
 const chat=source('src/pages/Chat.tsx')
 const extension=source('src/pages/Extensions.tsx')
 assert.match(chat,/#\/extensions\?tab=skills/)
 assert.match(extension,/URLSearchParams\(window\.location\.hash\.split\('\?'\)\[1\]/)
 assert.match(extension,/role="tablist"/)
 assert.match(extension,/role="tabpanel"/)
 assert.match(extension,/event\.key==='ArrowRight'/)
 assert.match(extension,/event\.key==='Home'/)
 assert.match(extension,/aria-selected=\{tab===/)
})

test('core autonomous task launcher uses the real SDK path in Tasks workspace',()=>{
 const tasks=source('src/pages/Tasks.tsx')
 const native=source('src/components/NativeAgentPanel.tsx')
 assert.match(tasks,/<NativeAgentPanel providers=\{providers\.value\} openRunId=\{selectedSdkRun\|\|undefined\}/)
 assert.match(tasks,/<SdkRunCard key=\{run\.id\} run=\{run\} onOpen=\{\(\)=>openSdkRun\(run\.id\)\}/)
 assert.match(tasks,/useRemote<SdkRunSummary\[\]>\('\/api\/sdk\/runs'/)
 assert.match(native,/if\(openRunId\)void selectHistory\(openRunId\)/)
 assert.match(tasks,/aria-expanded=\{composerOpen\}/)
 assert.match(native,/post<SdkRun>\('\/api\/sdk\/runs'/)
 assert.match(native,/idempotencyKey:retryStart\.current\.key/)
})

test('model account subpages are deep-linked and SDK task refresh uses SSE rather than redundant polling',()=>{
 const models=source('src/pages/Models.tsx')
 const search=source('src/components/FeatureSearch.tsx')
 const tasks=source('src/pages/Tasks.tsx')
 assert.match(models,/modelTabFromLocation\(\)/)
 assert.match(models,/#\/models\?tab=/)
 assert.match(search,/page==='models-cloud'/)
 assert.match(search,/page==='models-local'/)
 assert.match(search,/page==='models-oauth'/)
 assert.match(tasks,/useRemote<SdkRunSummary\[\]>\('\/api\/sdk\/runs'/)
 assert.doesNotMatch(tasks,/window\.setInterval/)
})

test('agents, activity and feature search remain visible from compact workspace navigation',()=>{
 const nav=source('src/components/WorkspaceShell.tsx')
 const css=source('src/styles/workspace.css')
 assert.match(nav,/\['home', 'tasks', 'agents', 'prompts', 'models', 'extensions', 'memory', 'activity', 'settings'\]/)
 assert.match(nav,/className="workspace-mobile-search"/)
 assert.match(css,/\.workspace-mobile-search > button \{ min-width: 44px; min-height: 44px;/)
})
