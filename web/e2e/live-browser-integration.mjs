// Browser -> real Rust server -> local deterministic OpenAI-style model ->
// durable SQLite receipts. No intercepted DOMINION API routes or cloud secrets.
import assert from 'node:assert/strict'
import {createServer} from 'node:http'
import net from 'node:net'
import {spawn} from 'node:child_process'
import {mkdtemp,mkdir,writeFile,rm,access} from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import {fileURLToPath} from 'node:url'
import {chromium} from 'playwright'

const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'../..')
const webRoot=path.join(root,'web/dist')
const binary=process.env.DOMINION_LIVE_BINARY||path.join(root,'target/debug/dominion')
await access(binary)
await access(path.join(webRoot,'index.html'))
const sandbox=await mkdtemp(path.join(os.tmpdir(),'dominion-browser-live-'))
let child,browser,modelServer
const observed=[]
const wait=async(fn,ms=30000)=>{
 const until=Date.now()+ms
 let last
 while(Date.now()<until){
  try{const result=await fn();if(result)return result}catch(e){last=e}
  await new Promise(resolve=>setTimeout(resolve,120))
 }
 throw last||Error('Timed out waiting for live DOMINION condition')
}
const freePort=()=>new Promise((resolve,reject)=>{
 const server=net.createServer()
 server.once('error',reject)
 server.listen(0,'127.0.0.1',()=>{
  const port=server.address().port
  server.close(error=>error?reject(error):resolve(port))
 })
})
const json=(res,data,status=200)=>{
 const body=JSON.stringify(data)
 res.writeHead(status,{'Content-Type':'application/json','Content-Length':Buffer.byteLength(body),'Connection':'close'})
 res.end(body)
}
try{
 const skillDir=path.join(sandbox,'.agents/skills/live-ui-contract')
 await mkdir(path.join(skillDir,'references'),{recursive:true})
 await writeFile(path.join(skillDir,'SKILL.md'),
  '---\nname: live-ui-contract\ndescription: Review live contract workflow\n---\nLIVE_SKILL_CONTEXT_MARKER\nUse verified evidence.\n')
 await writeFile(path.join(skillDir,'references/checklist.md'),'Check saved receipt and provider context.\n')
 modelServer=createServer(async(req,res)=>{
  try{
   if(req.method==='GET'&&req.url?.includes('/models')){
    json(res,{object:'list',data:[{id:'fixture-model',object:'model'}]})
    return
   }
   if(req.method!=='POST'||!req.url?.includes('/chat/completions')){
    json(res,{error:'No matching model route'},404)
    return
   }
   const chunks=[]
   for await(const chunk of req)chunks.push(chunk)
   const body=JSON.parse(Buffer.concat(chunks).toString('utf8'))
   observed.push(body)
   const messages=Array.isArray(body.messages)?body.messages:[]
   const wantsFile=JSON.stringify(messages).includes('REAL_BROWSER_WRITE_PROOF')
   const observedTool=messages.some(m=>m.role==='tool'
    ||(typeof m.content==='string'&&m.content.includes('Tool observation')))
   const requestedTool=wantsFile&&!observedTool
   const text=wantsFile?'REAL_BROWSER_FILE_CREATED':'LIVE_SERVER_ANSWER'
   const toolCall={index:0,id:'proof-write-call',type:'function',function:{
    name:'workspace_write',arguments:JSON.stringify({
     path:'live-tool-proof.txt',content:'applied-by-real-browser'
    })
   }}
   const events=requestedTool?[
    {choices:[{delta:{tool_calls:[toolCall]},finish_reason:'tool_calls'}]}
   ]:[
    {choices:[{delta:{content:text}}]},
    {choices:[{delta:{},finish_reason:'stop'}],
     usage:{prompt_tokens:90,completion_tokens:5,total_tokens:95}}
   ]
   if(body.stream){
    const payload=events.map(event=>'data: '+JSON.stringify(event)+'\n\n').join('')+
     'data: [DONE]\n\n'
    res.writeHead(200,{'Content-Type':'text/event-stream','Cache-Control':'no-cache',
     'Content-Length':Buffer.byteLength(payload),'Connection':'close'})
    res.end(payload)
   }else{
    const message=requestedTool?{
     role:'assistant',content:null,tool_calls:[toolCall]
    }:{role:'assistant',content:text}
    json(res,{choices:[{message,finish_reason:requestedTool?'tool_calls':'stop'}],
     usage:{prompt_tokens:90,completion_tokens:5,total_tokens:95}})
   }
  }catch(error){json(res,{error:String(error)},500)}
 })
 await new Promise((resolve,reject)=>{
  modelServer.once('error',reject)
  modelServer.listen(0,'127.0.0.1',resolve)
 })
 const modelPort=modelServer.address().port
 const port=await freePort()
 const origin='http://127.0.0.1:'+port
 const log=[]
 child=spawn(binary,[],{
  cwd:root,stdio:['pipe','pipe','pipe'],
  env:{...process.env,DOMINION_PORT:String(port),DOMINION_WORKSPACE:sandbox,
   DOMINION_DATA:path.join(sandbox,'runtime'),DOMINION_WEB:webRoot,
   DOMINION_NO_REEXEC:'1'},
 })
 for(const stream of [child.stdout,child.stderr]){
  stream.setEncoding('utf8')
  stream.on('data',data=>{log.push(data.slice(-5000))})
 }
 await wait(async()=>{
  if(child.exitCode!==null)throw Error('Rust server exited: '+log.slice(-8).join(''))
  const response=await fetch(origin+'/api/health',{signal:AbortSignal.timeout(1000)})
  return response.ok
 })
 const post=async(route,body)=>{
  const response=await fetch(origin+route,{method:'POST',
   headers:{'content-type':'application/json'},
   body:JSON.stringify(body),signal:AbortSignal.timeout(12000)})
  const parsed=await response.json()
  assert.equal(response.ok,true,route+': '+JSON.stringify(parsed))
  return parsed
 }
 const get=async(route)=>{
  const response=await fetch(origin+route,{signal:AbortSignal.timeout(12000)})
  assert.equal(response.ok,true,route+' HTTP '+response.status)
  return response.json()
 }
 const provider=await post('/api/providers',{
  name:'Live browser fixture',baseUrl:'http://127.0.0.1:'+modelPort+'/v1',
  model:'fixture-model',apiKey:'test',enabled:true,toolMode:'native'
 })
 assert.ok(provider.id)
 const contextError=[]
 browser=await chromium.launch({headless:true,args:['--no-sandbox']})
 const page=await browser.newPage({viewport:{width:1200,height:850}})
 page.on('pageerror',error=>contextError.push(error.message))
 await page.goto(origin+'/#/extensions')
 await page.getByRole('button',{name:/^스킬$|^Skills$/}).click()
 const source=page.locator('article').filter({
  has:page.getByRole('heading',{name:'live-ui-contract',exact:true})
 }).first()
 await source.getByRole('button',{name:/라이브러리에 추가|Add to library/}).click()
 const installed=page.locator('article').filter({
  has:page.getByRole('heading',{name:'live-ui-contract',exact:true})
 }).first()
 await installed.getByRole('button',{name:/^활성화$|^Enable$/}).waitFor()
 const skills=await get('/api/skills')
 const skill=skills.find(item=>item.name==='live-ui-contract')
 assert.ok(skill,'imported skill missing in real database')
 assert.equal(skill.enabled,false)
 assert.equal(skill.status,'draft')
 await installed.getByRole('button',{name:/^활성화$|^Enable$/}).click()
 await installed.getByRole('button',{name:/^비활성화$|^Disable$/}).waitFor()
 const approved=(await get('/api/skills')).find(item=>item.id===skill.id)
 assert.equal(approved.enabled,true)
 assert.ok(['approved','active'].includes(approved.status))

 const chatRoute=origin+'/#/chat?provider='+encodeURIComponent(provider.id)+'&model=fixture-model'
 await page.goto(chatRoute)
 const composer=page.locator('.conversation-composer textarea')
 await composer.waitFor()
 await composer.fill('Review live contract workflow')
 await page.locator('.conversation-composer-send').click()
 try{
  await page.getByText('LIVE_SERVER_ANSWER',{exact:false}).first().waitFor({timeout:40000})
 }catch(error){
  // Preserve the acceptance assertion, but expose host-side failure evidence.
  console.error('Live acceptance failed; provider requests:',observed.length,
   'executions:',JSON.stringify(await get('/api/executions?limit=10')),
   'page:',(await page.locator('body').innerText()).slice(-4000),
   'host:',log.slice(-8).join('').slice(-8000));
  throw error
 }
 await wait(()=>observed.length>0)
 assert.ok(observed.some(body=>body.messages?.some(msg=>
  JSON.stringify(msg).includes('LIVE_SKILL_CONTEXT_MARKER'))),
  'real provider must see approved Skill in the model context')
 await wait(async()=>{
  const executions=await get('/api/executions?limit=30')
  return executions.some(item=>item.status==='completed'&&item.modelCalls>0)
 })
 const executions=await get('/api/executions?limit=30')
 assert.ok(executions.some(e=>e.status==='completed'),'real durable execution record absent')
 const messages=await get('/api/sessions')
 assert.ok(messages.length>0,'live browser should create a durable session')

 const exportResponse=await fetch(origin+'/api/skills/'+encodeURIComponent(skill.id)+'/export')
 assert.equal(exportResponse.status,200,'real Skill export must succeed')
 assert.ok(exportResponse.headers.get('content-type')?.startsWith('text/markdown'))
 assert.ok((await exportResponse.text()).includes('LIVE_SKILL_CONTEXT_MARKER'))

 // Revocation must propagate all the way to the next real model call. A
 // toggled UI badge without the server-side permission changing fails here.
 await page.goto(origin+'/#/extensions')
 await page.getByRole('button',{name:/^스킬$|^Skills$/}).click()
 const toDisable=page.locator('article').filter({
  has:page.getByRole('heading',{name:'live-ui-contract',exact:true})
 }).first()
 await toDisable.getByRole('button',{name:/^비활성화$|^Disable$/}).click()
 await toDisable.getByRole('button',{name:/^활성화$|^Enable$/}).waitFor()
 const disabled=(await get('/api/skills')).find(item=>item.id===skill.id)
 assert.equal(disabled.enabled,false,'backend must persist revocation')

 const before=observed.length
 await page.goto(chatRoute)
 const nextComposer=page.locator('.conversation-composer textarea')
 await nextComposer.waitFor()
 await nextComposer.fill('Review live contract workflow after revocation')
 await page.locator('.conversation-composer-send').click()
 await wait(()=>observed.length>before,40000)
 const finalRequest=observed.at(-1)
 assert.ok(!finalRequest.messages?.some(msg=>
  JSON.stringify(msg).includes('LIVE_SKILL_CONTEXT_MARKER')),
  'revoked Skill must not leak into subsequent model context')
 await wait(async()=>{
  const entries=await get('/api/executions?limit=30')
  return entries.filter(item=>item.status==='completed'&&item.modelCalls>0).length>=2
 },40000)

 // A real autonomous job uses a separate UI entry point but the same Rust
 // provider, durable journal and task queue. No network interception.
 await page.goto(origin+'/#/tasks')
 await page.getByRole('button',{name:/자율 실행|Autonomous work/}).click()
 await page.locator('#sdk-goal').waitFor()
 await page.locator('#sdk-goal').fill('Summarize the words stable context in one sentence')
 const nativeSection=page.locator('section').filter({
  has:page.locator('#sdk-goal')
 }).first()
 const modelSelect=nativeSection.locator('select').first()
 await modelSelect.selectOption(provider.id)
 await nativeSection.getByRole('button',{name:/작업 시작|Start task/}).click()
 const native=await wait(async()=>{
  const runs=await get('/api/sdk/runs')
  return Array.isArray(runs)&&runs.find(run=>
   run.instruction==='Summarize the words stable context in one sentence'
   &&['completed','failed','denied','exhausted','needs_review','in_doubt'].includes(run.status))
 },50000)
 assert.equal(native.status,'completed',
  'real native SDK run should complete with the local fixture model: '+JSON.stringify(native))
 assert.ok(native.id,'native task must have a durable run ID')
 assert.equal(native.runRef?.executionId,native.id,
  'native job must link to its real execution journal')
 assert.equal(native.runRef?.surface,'sdk',
  'native job must use the shared SDK RunRef surface')
 assert.equal(native.runRef?.parentRunId,null)
 const evidenceButton=page.getByRole('button',{
  name:/실행·토큰 상세|Execution & token details/
 }).first()
 await evidenceButton.waitFor({timeout:20000})
 await evidenceButton.click()
 await page.getByText(/요청 구성|Request footprint/).first().waitFor({timeout:12000})

 // Exercise a genuine effect through Chat and its owner-approval UI.
 // The fake provider supplies only a model *proposal*; the Rust dispatcher
 // must stop the write until the user grants this exact call.
 await page.goto(chatRoute)
 const writeComposer=page.locator('.conversation-composer textarea')
 await writeComposer.waitFor()
 const toolsToggle=page.getByRole('button',{name:/기본 도구 사용|Use built-in tools/})
 if(await toolsToggle.getAttribute('aria-pressed')!=='true'){
  await toolsToggle.click()
 }
 await writeComposer.fill('REAL_BROWSER_WRITE_PROOF: Create live-tool-proof.txt with exact content applied-by-real-browser')
 await page.locator('.conversation-composer-send').click()
 await page.getByText('workspace_write',{exact:false}).first().waitFor({timeout:30000})
 const pendingApprovals=await get('/api/approvals')
 assert.ok(pendingApprovals.some(a=>a.tool==='workspace_write'&&a.status==='pending'),
  'write must be journaled as an exact pending owner decision')
 const proofFile=path.join(sandbox,'live-tool-proof.txt')
 await assert.rejects(access(proofFile),
  'workspace must remain untouched before user approval')
 const approveButton=page.getByRole('button',{name:/실행 승인|이 작업 1회 승인|Approve this action only|^Approve$/}).first()
 await approveButton.click()
 await wait(async()=>{
  try{return (await import('node:fs/promises')).readFile(proofFile,'utf8')
   .then(text=>text==='applied-by-real-browser')}catch{return false}
 },40000)
 await page.getByText('REAL_BROWSER_FILE_CREATED',{exact:false}).first().waitFor({timeout:40000})
 const audit=await get('/api/executions?limit=30')
 const latest=audit.find(e=>typeof e.request==='string'&&e.request.includes('REAL_BROWSER_WRITE_PROOF'))
 assert.ok(latest,'effectful live execution must be durable')
 const actions=await get('/api/executions/'+encodeURIComponent(latest.id)+'/operations')
 assert.ok(actions.some(op=>op.tool==='workspace_write'&&op.status==='completed'),
  'owner-approved file write needs a completed durable tool receipt')

 const crossOrigin=await fetch(origin+'/api/policy',{
  method:'POST',
  headers:{'content-type':'application/json','origin':'https://foreign.example.test'},
  body:JSON.stringify({autoApproveAll:true})
 })
 assert.equal(crossOrigin.status,403,'foreign origin must not change owner policy')
 assert.deepEqual(contextError,[],'unexpected React browser exceptions')

 console.log(JSON.stringify({
  result:'PASS',mode:'real-browser-real-rust-local-mock-provider',
  modelRequests:observed.length,executions:executions.length,
  skillId:skill.id,revocationVerified:true,nativeRunId:native.id,approvedToolReceipt:true,artifacts:'saved in live isolated SQLite'
 }))
}finally{
 if(browser)await browser.close().catch(()=>{})
 if(child){
  child.stdin.end()
  child.kill('SIGTERM')
  await new Promise(resolve=>{
   if(child.exitCode!==null){resolve();return}
   child.once('exit',resolve)
   setTimeout(()=>{child.kill('SIGKILL');resolve()},2000).unref()
  })
 }
 if(modelServer)await new Promise(resolve=>modelServer.close(()=>resolve()))
 await rm(sandbox,{recursive:true,force:true})
}
