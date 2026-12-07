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
