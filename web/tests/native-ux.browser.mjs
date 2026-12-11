// Real production frontend + real Rust HTTP server. No request interception,
// no live provider, no owner's database. History rows below are explicit fixtures.
import assert from 'node:assert/strict'
import {spawn} from 'node:child_process'
import {once} from 'node:events'
import {mkdtemp,mkdir,rm,writeFile} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {resolve,join} from 'node:path'
import {fileURLToPath} from 'node:url'
import {DatabaseSync} from 'node:sqlite'
import {chromium} from 'playwright'

const root=fileURLToPath(new URL('../../',import.meta.url))
const results=resolve(root,'web/test-results/native-ux')
await mkdir(results,{recursive:true})
const scratch=await mkdtemp(join(tmpdir(),'dominion-browser-'))
const workspace=join(scratch,'workspace'),data=join(scratch,'data')
await mkdir(workspace)
const env={...process.env,DOMINION_PORT:'0',DOMINION_HOME:scratch,DOMINION_DATA:data,
 DOMINION_WORKSPACE:workspace,DOMINION_WEB:resolve(root,'web/dist')}
delete env.DOMINION_ADMIN_TOKEN
delete env.DOMINION_DESKTOP_PARENT
let logs='',base='',browser,page,db
const child=spawn(resolve(root,'target/debug/dominion'),[],{cwd:scratch,env,stdio:['ignore','pipe','pipe']})
child.stdout.on('data',chunk=>{logs+=chunk;const match=logs.match(/listening on (http:\/\/127\.0\.0\.1:\d+)/);if(match)base=match[1]})
child.stderr.on('data',chunk=>{logs+=chunk})
let spawnError
child.on('error',e=>{spawnError=e})
const delay=ms=>new Promise(r=>setTimeout(r,ms))
async function until(fn,description,timeout=20000){
 const end=Date.now()+timeout
 let last
 while(Date.now()<end){try{if(await fn())return}catch(e){last=e}await delay(100)}
 throw Error('Timed out: '+description+(last?' ('+last.message+')':''))
}
async function api(path,body){
 const response=await fetch(base+path,{...(body===undefined?{}:{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(body)}),signal:AbortSignal.timeout(8000)})
 const value=await response.json()
 assert.ok(response.ok,path+' '+JSON.stringify(value))
 return value
}
const byText=text=>page.getByText(text,{exact:true})
const button=name=>page.getByRole('button',{name,exact:true})
const screenshot=name=>page.screenshot({path:join(results,name+'.png'),fullPage:true})
const navigate=async name=>{await page.goto(base+'/#/'+name,{waitUntil:'domcontentloaded'})}
const failures=[]
try{
 await until(async()=>{if(spawnError)throw spawnError;if(child.exitCode!==null)throw Error(logs);return base&&(await fetch(base+'/api/health')).ok},'isolated native server')
 // These read-only evidence fixtures test display fidelity. They are not
 // claimed as a real model execution or as a measured improvement.
 db=new DatabaseSync(join(data,'dominion.sqlite'))
 db.exec('PRAGMA busy_timeout=5000')
 const insert=db.prepare('INSERT INTO records(kind,id,data) VALUES(?,?,?)')
 const fixture=(kind,value)=>insert.run(kind,value.id,JSON.stringify(value))
 const now=new Date().toISOString()
 fixture('job',{id:'browser-job',kind:'prompt',status:'completed',createdAt:now,
  input:{prompt:'Browser native job fixture',sessionId:'browser-session'},
  result:{executionId:'browser-execution',apiKey:'BROWSER_NATIVE_JOB_SECRET'}})
 fixture('execution',{id:'browser-execution',sessionId:'browser-session',agentId:'fixture-agent',status:'completed',
  request:'Browser evidence fixture',startedAt:now,taskOutcome:'answered_unverified',verified:false,
  plan:'Inspect before writing',decomposition:{subtasks:[{id:'inspect',text:'Inspect workspace',status:'completed'},{id:'write',text:'Write after inspection',dependsOn:['inspect'],status:'pending'}]},
  adaptations:[{id:'fixture-repair',observation:{tool:'workspace_write',actual:'Fixture stale state'},hypotheses:[{id:'h1',claim:'Stale state'}],hypothesisResults:[{id:'h1',status:'refuted'}],selected:{tool:'workspace_read'}}],
  programCheckpoint:{programRevision:'fixture-v2',status:'paused',pendingOperationIds:['write']},
  acceptancePassed:false,acceptanceChecks:[{type:'file_exists',path:'fixture.txt'}]})
 fixture('strategy_decision',{id:'browser-execution',selected:'fixture-policy',policyRevision:'fixture-revision'})
 fixture('algorithm_usage',{id:'browser-usage',executionId:'browser-execution',kind:'memory.retrieval',revision:'fixture-revision',status:'unrated'})
 // Background agent approval fixture intentionally has no live waiter.
 // The real browser must route the owner to Activity, redact credentials,
 // and persist a denial instead of pretending it resumed a dead worker.
 fixture('approval',{id:'browser-approval',sessionId:'browser-session',
  runId:'browser-execution',status:'pending',tool:'workspace_write',
  args:{path:'report.txt',apiKey:'BROWSER_APPROVAL_SECRET_CANARY'},
  requestedAt:now})
 // Queued control record deliberately does not launch a worker. This tests
 // real steering admission + persistence, not application at a model boundary.
 fixture('session',{id:'browser-sdk-session',title:'Browser SDK control fixture',nativeSdkRunId:'browser-sdk'})
 fixture('sdk_run',{id:'browser-sdk',sessionId:'browser-sdk-session',status:'queued',instruction:'Browser SDK control fixture',createdAt:now})
 db.close();db=null
 browser=await chromium.launch({headless:true})
 page=await browser.newPage({viewport:{width:1440,height:1000}})
 page.setDefaultTimeout(15000)
 page.on('pageerror',e=>failures.push(e.message))
 page.on('dialog',d=>void d.accept())
 await page.addInitScript(()=>localStorage.setItem('dominion.locale','ko'))
 await navigate('home')
 await byText('사용자 승인 대기 1건').waitFor()
 await button('활동에서 확인').click()
 const approvalPanel=page.getByRole('region',{name:'승인이 필요한 작업'})
 await approvalPanel.waitFor()
 await approvalPanel.getByText('도구 요청과 실행 위치 확인').click()
 const privateEvidence=await approvalPanel.locator('pre').first().textContent()
 assert.ok(privateEvidence?.includes('[redacted]'),'owner API token must be redacted')
 assert.ok(!privateEvidence?.includes('BROWSER_APPROVAL_SECRET_CANARY'),
  'raw approval arguments must never appear in the DOM')
 await approvalPanel.getByRole('button',{name:'거부',exact:true}).click()
 await until(async()=>(await api('/api/approvals'))
  .every(item=>item.id!=='browser-approval'),'approval was persisted and removed from queue')
 const verify=new DatabaseSync(join(data,'dominion.sqlite'))
 const savedApproval=JSON.parse(verify.prepare(
  "SELECT data FROM records WHERE kind='approval' AND id='browser-approval'"
 ).get().data)
 assert.equal(savedApproval.status,'denied','denial must persist beyond the UI')
 assert.equal(savedApproval.orphaned,true,'no dead worker may claim a live resumed execution')
 verify.close()
 await screenshot('00-owner-approval')
 await navigate('memory')
 await byText('경험, 개선안, 알고리즘과 실험 기록').click()
 await button('알고리즘').click()
 await byText('알고리즘 관리 및 비교').waitFor()
 const category=page.getByLabel('알고리즘 종류')
 await category.waitFor()
 const groups=(await api('/api/algorithms')).kinds
 const group=groups.find(g=>g.kernels?.some(k=>k!=='expression'))
 assert.ok(group)
 await category.selectOption(group.kind)
 await button('실제 평가 실행').click()
 await byText('최근 평가 결과').waitFor()
 assert.ok((await api('/api/algorithms/evaluations')).items.length)
 await byText('알고리즘 후보 등록·생성').click()
 await page.getByLabel('후보 이름').fill('browser-ui-candidate')
 await page.getByLabel('실행 커널').selectOption(group.kernels.find(k=>k!=='expression'))
 await button('후보 등록').click()
 const candidate=page.locator('article').filter({has:byText('browser-ui-candidate')})
 await candidate.waitFor()
 const registered=(await api('/api/algorithms')).kinds.flatMap(g=>g.algorithms).find(r=>r.name==='browser-ui-candidate')
 assert.ok(registered)
 await candidate.getByRole('button',{name:'수동 전환',exact:true}).click()
 await until(async()=> (await api('/api/algorithms')).kinds.flatMap(g=>g.algorithms).find(r=>r.id===registered.id)?.status==='active','native activation')
 await candidate.getByRole('button',{name:'비활성화',exact:true}).click()
 await until(async()=> (await api('/api/algorithms')).kinds.flatMap(g=>g.algorithms).find(r=>r.id===registered.id)?.status==='disabled','native disable')
 await screenshot('01-algorithm-management')
 await navigate('activity')
 await byText('Browser native job fixture').waitFor()
 await button('네이티브 실행 검증 기록').click()
 await byText('응답 저장 · 미검증').waitFor()
 await byText('작업 결과 펼치기').click()
 const jobReceipt=await page.getByText('작업 결과 펼치기')
  .locator('..').locator('pre').textContent()
 assert.ok(jobReceipt?.includes('[redacted]'),
  'job result must mask provider credentials in native browser')
 assert.ok(!jobReceipt?.includes('BROWSER_NATIVE_JOB_SECRET'),
  'job result must not expose raw token')
 await screenshot('02-job-native-proof')
 // Collapse the job's nested inspector before opening the independent native
 // run in Activity. Both surfaces correctly expose the same details button.
 await button('네이티브 실행 검증 기록').click()
 await page.getByRole('button').filter({has:byText('Browser evidence fixture')}).click()
 await button('사용량·작업 내역').click()
 assert.equal(await byText('실제 사용 알고리즘과 선택 근거').count(),0,'사용량을 열어도 내부 진단은 접혀 있어야 함')
 await button('내부 진단 기록').click()
 await byText('실제 사용 알고리즘과 선택 근거').waitFor()
 await byText('작업 분해와 의존성').waitFor()
 await byText('프로그램 재구성 및 복구 지점').waitFor()
 await byText('실패 원인 분석과 대체 전략').waitFor()
 await byText('최종 완료 조건').waitFor()
 assert.ok(await byText('미충족').isVisible())
 await screenshot('02-native-execution-evidence')
 await navigate('connections')
 await button('플러그인').click()
 const sdkPanel=page.getByRole('region',{name:'SDK 연결 및 실행 기록',exact:true})
 await sdkPanel.getByRole('button').filter({has:byText('Browser SDK control fixture')}).click()
 await page.getByLabel('새 지시').fill('추가 지시 브라우저 검증')
 await button('지시 전달').click()
 await until(async()=> (await api('/api/sdk/runs/browser-sdk')).steering?.some(s=>s.instruction==='추가 지시 브라우저 검증'),'native steering receipt')
 await byText('추가 지시 브라우저 검증').waitFor()
 await screenshot('03-sdk-steering')
 // Changing the existing connection tabs must render the requested content,
 // not preserve the old React child state. Verify the real built CSS too.
 const tabs=page.locator('nav.connection-tabs')
 await tabs.getByRole('button',{name:'스킬',exact:true}).click()
 await page.getByRole('region',{name:'스킬',exact:true}).waitFor()
 assert.equal(await sdkPanel.count(),0,'SDK run panel must leave the skills tab')
 await tabs.getByRole('button',{name:'설치됨',exact:true}).click()
 const installedToggle=page.locator('.plugin-directory-scroll label').filter({hasText:'설치된 항목만'}).locator('input[type=checkbox]')
 await installedToggle.waitFor()
 assert.equal(await installedToggle.isChecked(),true,'Installed tab must activate the installed filter')
 await tabs.getByRole('button',{name:'MCP 마켓',exact:true}).click()
 await installedToggle.waitFor()
 assert.equal(await installedToggle.isChecked(),false,'Returning to the marketplace must remove the installed-only filter')
 const pluginShell=page.locator('.dominion-plugin-workspace').first()
 await pluginShell.waitFor()
 const pluginColors=await pluginShell.evaluate(element=>{
  const computed=getComputedStyle(element)
  return {accent:computed.getPropertyValue('--accent').trim(),brand:computed.getPropertyValue('--color-brand').trim()}
 })
 assert.equal(pluginColors.accent.toLowerCase(),pluginColors.brand.toLowerCase(),'embedded plugin workspace must inherit the current DOMINION brand token')
 await tabs.getByRole('button',{name:'플러그인',exact:true}).click()
 await sdkPanel.waitFor()
 await page.setViewportSize({width:390,height:844})
 await screenshot('04-sdk-mobile')
 // Modal and document language checks run on the real production UI.
 await page.setViewportSize({width:1440,height:1000})
 // A hash-only page.goto can move browser focus back to <body> after React's
 // layout effects. Test the actual user action that opens the settings modal.
 await navigate('chat')
 await page.locator('.conversation-settings').click()
 const settingsDialog=page.getByRole('dialog',{name:'설정',exact:true})
 await settingsDialog.waitFor()
 try {
  await until(()=>settingsDialog.evaluate(element=>element.contains(document.activeElement)),'initial keyboard focus inside the settings modal',3000)
 } catch (error) {
  console.error('Focus details:',await settingsDialog.evaluate(element=>({
   active:document.activeElement?.outerHTML?.slice(0,400),
   dialog:element.outerHTML.slice(0,250),
   connected:element.isConnected,
   visibility:getComputedStyle(element).visibility,
   tabIndex:element.tabIndex
  })))
  throw error
 }
 const language=page.locator('select:has(option[value="en"])').first()
 await language.selectOption('en')
 assert.equal(await page.locator('html').getAttribute('lang'),'en','English UI must set document language')
 await language.selectOption('ko')
 assert.equal(await page.locator('html').getAttribute('lang'),'ko','Korean UI must restore document language')
 assert.deepEqual(failures,[],'uncaught browser errors')
 console.log('PASS: redacted background approvals, native algorithm, evidence, SDK steering, plugin tabs, modal focus and locale')
}catch(e){
 if(page)await screenshot('failure').catch(()=>{})
 throw e
}finally{
 db?.close()
 await browser?.close()
 if(child.exitCode===null&&child.signalCode===null){child.kill('SIGTERM');await Promise.race([once(child,'exit'),delay(3000)]);if(child.exitCode===null&&child.signalCode===null)child.kill('SIGKILL')}
 await writeFile(join(results,'server.log'),logs)
 await writeFile(join(results,'browser-errors.json'),JSON.stringify(failures,null,2))
 await rm(scratch,{recursive:true,force:true})
}
