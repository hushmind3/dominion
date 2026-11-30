import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
const root=fileURLToPath(new URL('../',import.meta.url))
const read=path=>readFileSync(root+path,'utf8')

test('owner credentials invalidate private conversation state and cached routes',()=>{
 const profile=read('src/components/OwnerProfile.tsx')
 const drafts=read('src/hooks/useChatDraft.ts')
 const chat=read('src/pages/Chat.tsx')
 const rooms=read('src/pages/Rooms.tsx')
 assert.match(profile,/revision\.current\+=1\s+updateProfile\(defaultOwnerProfile\)\s+load\(\)/)
 assert.match(profile,/ownerEpoch\.current\+=1/)
 assert.match(profile,/saveController\.current\?\.abort\(\)/)
 assert.match(profile,/imageReader\.current\?\.abort\(\)/)
 assert.match(profile,/ownerEpoch\.current!==generation\|\|controller\.signal\.aborted/)
 assert.match(drafts,/drafts\.current\.clear\(\)/)
 assert.match(drafts,/updateValue\(''\)/)
 assert.match(chat,/stream\.current\?\.abort\(\)/)
 assert.match(chat,/pendingTurn\.current=null/)
 assert.match(chat,/setAttachmentDrafts\(\{\}\)/)
 assert.match(chat,/setTurnSession\(undefined\)/)
 assert.match(chat,/onSession\(undefined\)/)
 assert.match(rooms,/localStorage\.removeItem\('dominion\.room\.selected'\)/)
 for(const source of [profile,drafts,chat,rooms]){
  assert.match(source,/addEventListener\('dominion-auth-changed'/)
  assert.match(source,/removeEventListener\('dominion-auth-changed'/)
 }
})

test('native SDK task controls isolate owner generations and reconcile through live events',()=>{
 const panel=read('src/components/NativeAgentPanel.tsx')
 assert.match(panel,/\+\+selectionGeneration\.current\s+operationInFlight\.current=false/)
 assert.match(panel,/setRun\(null\);setHistory\(\[\]\)/)
 assert.match(panel,/retryStart\.current=null/)
 assert.match(panel,/if\(generation!==selectionGeneration\.current\)return/)
 assert.match(panel,/endOperation\(generation\)/)
 assert.match(panel,/matchesRefreshTarget\(target,/)
 assert.match(panel,/window\.addEventListener\('dominion-data-change',scoped\)/)
 assert.match(panel,/const timer=setInterval\(refresh,12000\)/)
})

test('room inference capability cache invalidates on owner credential change',()=>{
 const source=read('src/hooks/useInferenceSupport.ts')
 assert.match(source,/window\.addEventListener\('dominion-auth-changed',load\)/)
 assert.match(source,/window\.removeEventListener\('dominion-auth-changed',load\)/)
 assert.match(source,/controller\?\.abort\(\)/)
})

test('run timeline and token insights react to scoped SSE without frequent polling',()=>{
 const timeline=read('src/components/RunEventTimeline.tsx')
 const insights=read('src/components/ExecutionInsights.tsx')
 assert.match(timeline,/window\.addEventListener\('dominion-auth-changed',reset\)/)
 assert.match(timeline,/matchesRefreshTarget\(target,/)
 assert.match(timeline,/window\.addEventListener\('dominion-data-change',onScoped\)/)
 assert.match(timeline,/window\.setInterval\(onGlobal,15000\)/)
 assert.match(insights,/encodeURIComponent\(executionId\):null,null,true\)/)
})

test('engine header status restarts old requests on credentials switch',()=>{
 const hook=read('src/hooks/useEngineStatus.ts')
 assert.match(hook,/statusRequest\?\.abort\(\);statusRequest=undefined/)
 assert.match(hook,/approvalRequest\?\.abort\(\);approvalRequest=undefined/)
 assert.match(hook,/setStatus\(initialStatus\)/)
 assert.match(hook,/if\(statusRequest===controller\)statusRequest=undefined/)
 assert.match(hook,/window\.addEventListener\('dominion-auth-changed',onAuthChanged\)/)
})
