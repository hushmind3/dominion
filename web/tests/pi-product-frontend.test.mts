import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {piJobRunning,piJobSession,piJobVerified,type PiProductJob} from '../src/features/piJobs.ts'

const read=(path:string)=>readFileSync(fileURLToPath(new URL('../../'+path,import.meta.url)),'utf8')
test('Pi product jobs distinguish queued, uncertain and verified states',()=>{
 const queued:PiProductJob={id:'job1',kind:'prompt',status:'queued'}
 const running:PiProductJob={...queued,status:'running',nativeSessionId:'native1'}
 const completed:PiProductJob={...queued,status:'completed',result:{taskOutcome:'answered_unverified'}}
 assert.equal(piJobRunning(queued),true)
 assert.equal(piJobRunning(running),true)
 assert.equal(piJobRunning(completed),false)
 assert.equal(piJobVerified(completed),false)
 assert.equal(piJobVerified({...completed,result:{taskOutcome:'succeeded'}}),true)
 assert.equal(piJobSession(running),'native1')
 assert.equal(piJobSession({...completed,executions:[{id:'work1',sessionId:'worker-native'}]}),'worker-native')
})

test('original home task form and execution surfaces call real Pi product jobs',()=>{
 const panel=read('web/src/components/NativeAgentPanel.tsx')
 const monitor=read('web/src/components/ExecutionMonitor.tsx')
 const timeline=read('web/src/pages/operations/ExecutionTimeline.tsx')
 for(const source of [panel,monitor,timeline]){
  assert.match(source,/['"]\/api\/jobs['"]/)
  assert.doesNotMatch(source,/\/api\/(sdk\/runs|executions)(?:\/|['"])/)
 }
 assert.match(panel,/piWorkspace\(\)/)
 assert.match(panel,/ModelPicker/)
 assert.match(panel,/\+encodeURIComponent\(run\.id\)\+'\/cancel'/)
 assert.match(monitor,/workspaceDir=await piWorkspace\(\)/)
 assert.match(timeline,/PiProductJob/)
})

test('home and activity screens do not use unported Rust backend endpoints',()=>{
 const home=read('web/src/pages/Home.tsx')
 const operations=read('web/src/pages/Operations.tsx')
 assert.doesNotMatch(home,/\/api\/model-library\/runtime/)
 assert.match(operations,/section==='activity'&&!piWebEnabled\?'\/api\/audit':null/)
 assert.match(operations,/section==='activity'&&!piWebEnabled\?'\/api\/browser\/status':null/)
 assert.match(operations,/auditRows=piWebEnabled\?jobs\.value/)
})

test('Pi mode routes model catalogue, local runtime and free-model screens to native Pi',()=>{
 const hub=read('web/src/pages/Models.tsx')
 const hook=read('web/src/hooks/useModelHub.ts')
 const nativeCatalog=read('web/src/features/PiNativeProviderCatalog.tsx')
 const nativeLocal=read('web/src/features/PiNativeLocalModels.tsx')
 const nativeFree=read('web/src/features/PiNativeFreeModels.tsx')
 assert.match(hub,/piWebEnabled\?tab==='catalog'\?<PiNativeProviderCatalog/)
 assert.match(hub,/piWebEnabled\?<><WindowsModelLibrary\/><PiNativeLocalModels/)
 assert.match(hub,/piWebEnabled\?<WindowsModelLibrary view="search"/)
 const library=read('web/src/features/WindowsModelLibrary.tsx')
 const chat=read('web/src/pages/Chat.tsx')
 const picker=read('web/src/components/chat/ConversationTargetPicker.tsx')
 assert.match(library,/\/product-api\/local-models/)
 assert.match(chat,/\/product-api\/local-models/)
 assert.doesNotMatch(chat,/\/api\/model-library\//)
 assert.match(picker,/setView\('local'\);setQuery\(''\);onLocalOpen\(\)/)
 assert.match(hub,/piWebEnabled\?tab==='free'\?<PiNativeFreeModels/)
 assert.match(hub,/!piWebEnabled&&<ModelAccountsPanel/)
 assert.match(hook,/tab==='catalog'&&!piWebEnabled/)
 for(const source of [nativeCatalog,nativeLocal,nativeFree]){
  assert.match(source,/piApi\('\/api\/models'\)/)
  assert.doesNotMatch(source,/\/api\/model-library\//)
 }
})

test('plugin question assistant uses native Pi session mode and SSE completion',()=>{
 const src=read('web/src/pages/extensions/PluginAssistant.tsx')
 assert.match(src,/conversationMode:'agent',toolsExecutionEnabled:true/)
 assert.match(src,/event\.type==='assistant_saved'/)
 assert.match(src,/event\.type==='done'/)
 assert.doesNotMatch(src,/chatMode:'agent'|event\.type==='owner_saved'/)
})
