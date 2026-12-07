import assert from 'node:assert/strict';
import {createServer} from 'node:http';
import {once} from 'node:events';
import {spawn} from 'node:child_process';
import {mkdir,mkdtemp,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {chromium} from '../web/node_modules/playwright/index.mjs';
import {installMemoryExtension} from '../src/product/install-memory.mjs';
const dir=await mkdtemp(join(tmpdir(),'dominion-stock-e2e-'));
async function waitUntil(fn,timeout=30000){
 const deadline=Date.now()+timeout
 while(Date.now()<deadline){
  if(await fn())return
  await new Promise(ok=>setTimeout(ok,250))
 }
 throw Error('Pi browser condition did not become true within '+timeout+'ms')
}
async function waitForProductJob(page,id,timeout=90000){
 const deadline=Date.now()+timeout
 while(Date.now()<deadline){
  const job=await page.evaluate(async jobId=>{
   const r=await fetch('/product-api/jobs/'+encodeURIComponent(jobId),{cache:'no-store'})
   if(!r.ok)throw Error('Product job HTTP '+r.status)
   return r.json()
  },id)
  if(['failed','cancelled','needs_review'].includes(job.status))throw Error('Pi product job '+id+' '+job.status+': '+(job.error||'inspect native session'))
  if(job.status==='completed')return job
  await new Promise(ok=>setTimeout(ok,250))
 }
 throw Error('Pi product job '+id+' did not complete within '+timeout+'ms')
}

let app,browser,requests=0;
const modelBodies=[];
const model=createServer(async(req,res)=>{
 if(!req.url.endsWith('/chat/completions')){res.writeHead(404);res.end();return}
 const chunks=[];for await(const chunk of req)chunks.push(chunk);modelBodies.push(Buffer.concat(chunks).toString('utf8'));requests++;
 res.writeHead(200,{'content-type':'text/event-stream'});
 for(const [delta,finish_reason] of [[{role:'assistant',content:'STOCK_PI_BROWSER_OK'},null],[{},'stop']])res.write('data: '+JSON.stringify({id:'stock',object:'chat.completion.chunk',created:1796200000,model:'fixture',choices:[{index:0,delta,finish_reason}]})+'\n\n');
 res.end('data: [DONE]\n\n');
});
try{
 model.listen(0,'127.0.0.1');await once(model,'listening');
 await writeFile(join(dir,'models.json'),JSON.stringify({providers:{fixture:{baseUrl:'http://127.0.0.1:'+model.address().port+'/v1',api:'openai-completions',apiKey:'fixture-local-only',models:[{id:'fixture',name:'Fixture',contextWindow:32000,maxTokens:2048,reasoning:false}]}}}));
 await writeFile(join(dir,'settings.json'),JSON.stringify({defaultProvider:'fixture',defaultModel:'fixture'}));
 assert.equal((await installMemoryExtension(dir)).installed,true); // Ephemeral fixture profile only
 app=spawn(process.execPath,['scripts/start-dominion-pi-web.mjs'],{env:{...process.env,PI_CODING_AGENT_DIR:dir,PI_WEB_NO_OPEN:'1',DOMINION_PI_WEB_PORT:'30142'},stdio:'inherit',detached:process.platform!=='win32'});
 let ready=false;for(let i=0;i<120;i++){if(app.exitCode!==null)throw Error('launcher exited '+app.exitCode);try{if((await fetch('http://127.0.0.1:4322/pi-api/agent/running',{signal:AbortSignal.timeout(1500)})).ok){ready=true;break}}catch{}await new Promise(r=>setTimeout(r,1000))}
 assert.ok(ready);
 browser=await chromium.launch({headless:true,args:['--no-sandbox']});
 const page=await browser.newPage();
 await page.goto('http://127.0.0.1:4322');
 await page.locator('textarea').first().waitFor({timeout:30000});
 // Register a keyless local endpoint through the same adapter used by the DOMINION provider dialog.
 const localRegistration=await page.evaluate(async baseUrl=>{
  const {piWebFetch}=await import('/src/pi-web.ts');
  const response=await piWebFetch('/api/providers',{method:'POST',body:JSON.stringify({name:'Local regression',baseUrl,kind:'openai',local:true,model:'fixture'})});
  const result=await response.json();if(!response.ok)throw Error(result.error);return result;
 },'http://127.0.0.1:'+model.address().port+'/v1');
 assert.equal(localRegistration.local,true);
 await waitUntil(()=>page.evaluate(async id=>{const {piApi}=await import('/src/pi-web.ts');const result=await piApi('/api/models');return result.modelList.some(m=>m.provider===id&&m.id==='fixture')},localRegistration.id));
 const localJob=await page.evaluate(async providerId=>{
  const {piWorkspace}=await import('/src/pi-web.ts');
  const r=await fetch('/product-api/jobs',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({kind:'prompt',input:{prompt:'Keyless local provider regression',workspaceDir:await piWorkspace(),providerId,model:'fixture',toolsEnabled:false}})});
  const d=await r.json();if(!r.ok)throw Error(d.error);return d;
 },localRegistration.id);
 await waitForProductJob(page,localJob.id);
 assert.ok(modelBodies.some(body=>body.includes('Keyless local provider regression')));
 await page.evaluate(async id=>{const {piWebFetch}=await import('/src/pi-web.ts');const r=await piWebFetch('/api/providers/'+encodeURIComponent(id),{method:'DELETE'});if(!r.ok)throw Error((await r.json()).error)},localRegistration.id);
 console.log('PASS DOMINION keyless local provider registration, native model selection and execution');
 // Actual UI input -> native Pi RPC/SSE; use only stock Pi runtime.
 await page.getByRole('button',{name:'일반 대화',exact:true}).click();
 await page.getByRole('button',{name:'대화 상대 선택',exact:true}).click();

 try{
  await page.getByRole('button',{name:'Fixture',exact:true}).click({timeout:25000});
 }catch(error){
  // Never paper over missing model selection: report the real provider,
  // model, and rendered dialog states to identify an SDK or UI regression.
  const evidence=await page.evaluate(async()=>{
   const read=async url=>{try{const r=await fetch(url);return {status:r.status,data:await r.json()}}catch(e){return {error:String(e)}}};
   return {providers:await read('/pi-api/models?cwd='+encodeURIComponent((await read('/pi-api/default-cwd')).data?.cwd||'')),dialog:document.querySelector('[role="dialog"]')?.textContent?.slice(0,1200),errors:[...document.querySelectorAll('[role="alert"]')].map(node=>node.textContent)}
  });
  await mkdir('artifacts',{recursive:true});await page.screenshot({path:'artifacts/model-picker-diagnostic.png',fullPage:true});
  console.error('DOMINION_MODEL_PICKER_DIAG',JSON.stringify(evidence));
  throw error;
 }
 const sent=page.waitForRequest(req=>req.method()==='POST'&&/\/pi-api\/agent\/[^/]+$/.test(new URL(req.url()).pathname)&&req.postDataJSON()?.type==='prompt',{timeout:60000});
 await page.locator('textarea').first().fill("Say hello");
 await page.locator('button.conversation-composer-send').click();
 const prompt=await sent;
 const id=decodeURIComponent(new URL(prompt.url()).pathname.split('/').at(-1));
 await page.getByText('STOCK_PI_BROWSER_OK',{exact:true}).first().waitFor({timeout:90000});
 const history=await page.evaluate(async id=>{return fetch('/pi-api/sessions/'+encodeURIComponent(id)+'?tail=1000').then(r=>r.json())},id);
 assert.ok(history.context.messages.some(m=>m.role==='assistant'&&JSON.stringify(m.content).includes('STOCK_PI_BROWSER_OK')));
 assert.ok(requests>0);
 
 await page.goto('http://127.0.0.1:4322/#/chat?session='+encodeURIComponent(id));
 await page.getByText('STOCK_PI_BROWSER_OK',{exact:true}).first().waitFor({timeout:30000});
 await mkdir('artifacts',{recursive:true});await page.screenshot({path:'artifacts/stock-pi-web.png',fullPage:true});
 await page.goto('http://127.0.0.1:4322/#/settings');
 const mode=page.getByLabel('Code Mode 활성화',{exact:true});
 await mode.waitFor({timeout:30000});
 await mode.selectOption('always');
 await waitUntil(()=>page.evaluate(async()=>{const {piApi}=await import('/src/pi-web.ts');return (await piApi('/api/tools/settings')).codemode==='always'}));
 await mode.selectOption('automatic');
 await waitUntil(()=>page.evaluate(async()=>{const {piApi}=await import('/src/pi-web.ts');return (await piApi('/api/tools/settings')).codemode==='automatic'}));
 const queue=page.getByLabel('후속 요청 처리',{exact:true});
 await queue.selectOption('all');
 await waitUntil(()=>page.evaluate(async()=>{const {piApi}=await import('/src/pi-web.ts');return (await piApi('/api/queue-modes')).followUpMode==='all'}));
 await queue.selectOption('one-at-a-time');
 await waitUntil(()=>page.evaluate(async()=>{const {piApi}=await import('/src/pi-web.ts');return (await piApi('/api/queue-modes')).followUpMode==='one-at-a-time'}));
 await page.screenshot({path:'artifacts/stock-pi-tool-settings.png',fullPage:true});
 // Exercise the retained collaboration, context and package pages against the same real session.
 await page.goto('http://127.0.0.1:4322/#/rooms');
 await page.getByRole('button',{name:'Pi 실행 세션',exact:true}).click();
 await page.getByRole('button',{name:'메인 대화 열기',exact:true}).waitFor({timeout:30000});
 const sideResponse=page.waitForResponse(res=>res.request().method()==='POST'&&new URL(res.url()).pathname==='/pi-api/sessions/'+encodeURIComponent(id)+'/fork');
 await page.getByRole('button',{name:'사이드 대화',exact:true}).click();
 const side=await (await sideResponse).json();assert.equal(side.session.relation.kind,'side');assert.equal(side.session.relation.parentSessionId,id);
 // Actual product room and scheduled prompt execute through the installed Pi distribution.
 const roomCreated=await page.evaluate(async()=>{
  const {piApi,piWorkspace}=await import('/src/pi-web.ts');
  const cwd=await piWorkspace(),p=await piApi('/api/subagents/profiles?cwd='+encodeURIComponent(cwd));
  const members=p.profiles.filter(a=>a.enabled!==false).slice(0,2).map(a=>a.scope+':'+a.name);
  if(!members.length)throw Error('No installed Pi profiles');
  const r=await fetch('/product-api/rooms',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({name:'원본 그룹 검증',agentIds:members,cwd,rounds:1,maxTurns:members.length,models:[{providerId:'fixture',model:'fixture'}]})});
  const d=await r.json();if(!r.ok)throw Error(d.error);return d;
 });
 await page.goto('http://127.0.0.1:4322/#/rooms');
 await page.getByRole('button',{name:'그룹 대화',exact:true}).click();
 // A one-room list auto-selects its sole room; the preserved sidebar can be collapsed.
 await page.locator('.page-rooms textarea').first().waitFor({state:'visible',timeout:30000});
 const admitted=page.waitForResponse(res=>res.request().method()==='POST'&&new URL(res.url()).pathname==='/product-api/rooms/'+roomCreated.id+'/messages');
 await page.locator('.page-rooms textarea').first().fill('모두 응답하세요.');
 await page.locator('.page-rooms button.conversation-composer-send').click();
 const group=await (await admitted).json();assert.ok(group.job?.id,JSON.stringify(group));
 assert.deepEqual(group.job.speakers,roomCreated.agentIds,'Room must schedule every explicit participant');
 await waitForProductJob(page,group.job.id);
 const groupRows=await page.evaluate(id=>fetch('/product-api/rooms/'+id+'/messages').then(r=>r.json()),roomCreated.id);
 assert.equal(groupRows.filter(m=>m.role==='assistant').length,roomCreated.agentIds.length);
 for(const m of groupRows.filter(m=>m.role==='assistant')){
  const transcript=await page.evaluate(id=>fetch('/pi-api/sessions/'+encodeURIComponent(id)+'?tail=1000').then(r=>r.json()),m.metadata.nativeSessionId);
  assert.ok(transcript.context.messages.some(x=>x.role==='assistant'&&JSON.stringify(x.content).includes(m.content)));
 }
 await page.locator('.page-rooms').getByText('STOCK_PI_BROWSER_OK',{exact:true}).filter({visible:true}).first().waitFor({timeout:30000});
 await page.screenshot({path:'artifacts/stock-pi-original-group.png',fullPage:true});
 const scheduled=await page.evaluate(async cwd=>{const r=await fetch('/product-api/jobs',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({kind:'prompt',runAt:new Date(Date.now()+3000).toISOString(),input:{prompt:'Scheduled fixture job',workspaceDir:cwd,providerId:'fixture',model:'fixture',toolsEnabled:false}})});const d=await r.json();if(!r.ok)throw Error(d.error);return d},roomCreated.cwd);
 assert.equal(scheduled.status,'queued');
 const finishedScheduled=await waitForProductJob(page,scheduled.id);assert.equal(finishedScheduled.result?.text,'STOCK_PI_BROWSER_OK');
 console.log('PASS original group composer -> native Pi participant sessions, real scheduled prompt and persisted replies');
 // End-to-end recurring Pi prompt: exactly one future sibling after the first
 // completed native Pi session, then cancel that sibling to avoid cost.
 const recurring=await page.evaluate(async cwd=>{
  const r=await fetch('/product-api/jobs',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({kind:'prompt',input:{prompt:'Recurrence fixture job',workspaceDir:cwd,providerId:'fixture',model:'fixture',toolsEnabled:false},repeat:{everyMinutes:15,maxRuns:2},confirmRepeat:true})});
  const data=await r.json();if(!r.ok)throw Error('Repeat registration failed '+JSON.stringify(data));return data;
 },roomCreated.cwd);
 const firstRepeat=await waitForProductJob(page,recurring.id);
 assert.ok(firstRepeat.nextRepeatId,'Original Pi job must link a future recurrence');
 const futureRepeat=await page.evaluate(async jobId=>{
  const r=await fetch('/product-api/jobs/'+encodeURIComponent(jobId));if(!r.ok)throw Error('No successor');return r.json();
 },firstRepeat.nextRepeatId);
 assert.equal(futureRepeat.status,'queued');
 assert.equal(futureRepeat.repeat.sequence,2);
 assert.equal(futureRepeat.repeat.remaining,0);
 assert.ok(Date.parse(futureRepeat.runAt)>Date.now()+14*60000);
 const cancellation=await page.evaluate(async jobId=>{
  const r=await fetch('/product-api/jobs/'+encodeURIComponent(jobId)+'/cancel',{method:'POST',headers:{'content-type':'application/json'},body:'{}'});
  if(!r.ok)throw Error('Cancel successor failed '+r.status);return r.json();
 },futureRepeat.id);
 assert.equal(cancellation.status,'cancelled');
 console.log('PASS real Pi recurring job persisted once, scheduled the future successor and honoured cancellation');

 await page.goto('http://127.0.0.1:4322/#/memory');
 await page.locator('textarea[maxlength="2000"]:visible').first().waitFor({timeout:30000});
 // Owner-created fact via original branch2 memory form, not a synthetic UI response.
 await page.locator('textarea[maxlength="2000"]:visible').first().fill('DOMINION 기억 원본 UI 테스트 6F8AB1');
 // Match the actual Korean label from the retained branch2 UI ('memory.save').
 // A missing button must fail as a rendering issue, not as a silent test timeout.
 const memorySave=page.getByRole('button',{name:'기억 저장',exact:true}).filter({visible:true}).first();
 await memorySave.waitFor({state:'visible',timeout:15000});
 await waitUntil(()=>memorySave.isEnabled(),10000);
 const memoryResponse=page.waitForResponse(res=>res.request().method()==='POST'&&new URL(res.url()).pathname==='/product-api/memories',{timeout:15000});
 await memorySave.click();
 const savedMemoryResponse=await memoryResponse;
 assert.equal(savedMemoryResponse.status(),201,'Real product memory write must succeed');
 const savedMemory=await savedMemoryResponse.json();
 assert.equal(savedMemory.text,'DOMINION 기억 원본 UI 테스트 6F8AB1');
 assert.ok(savedMemory.id,'Real product memory must provide a persistent ID');
 await page.getByText(savedMemory.text,{exact:true}).filter({visible:true}).first().waitFor({timeout:30000});
 // Read the actual SQLite-backed product API again after a full page reload;
 // the newly rendered state alone is not proof of persistence.
 await page.reload();
 await page.getByText(savedMemory.text,{exact:true}).filter({visible:true}).first().waitFor({timeout:30000});
 const persistedMemories=await page.evaluate(async()=>{const r=await fetch('/product-api/memories',{cache:'no-store'});if(!r.ok)throw Error('Memory listing HTTP '+r.status);return r.json()});
 assert.ok(Array.isArray(persistedMemories)&&persistedMemories.some(m=>m.id===savedMemory.id&&m.text===savedMemory.text),'Saved memory must be retrievable from the product database');
 // Verify the actual Pi model provider receives a previously stored fact.
 // The sentinel is never present in the new user prompt.
 // The initial conversation above is explicitly Chat only. Stock Pi Web
 // skips all extensions in Chat only; use a real Coding-agent Pi session.
 const nativeCodingSession=await page.evaluate(async cwd=>{
  const r=await fetch('/pi-api/agent/new',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({type:'ensure_session',cwd,provider:'fixture',modelId:'fixture',toolNames:['read']})});
  const d=await r.json();if(!r.ok||!d.sessionId)throw Error('Native Coding session creation failed: '+JSON.stringify(d));return d;
 },roomCreated.cwd);
 const recallSessionId=nativeCodingSession.sessionId;
 const beforeRecall=modelBodies.length;
 const nativeTools=await page.evaluate(async sessionId=>{
  const r=await fetch('/pi-api/agent/'+encodeURIComponent(sessionId),{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({type:'get_tools'})});
  return r.json();
 },recallSessionId);
 console.log('MEMORY_EXTENSION_DIAG',JSON.stringify({nativeTools:nativeTools?.data?.map(x=>({name:x.name,active:x.active})),savedMemoryId:savedMemory.id,codingSessionId:recallSessionId}));
 await page.evaluate(async sessionId=>{
  const r=await fetch('/pi-api/agent/'+encodeURIComponent(sessionId),{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({type:'prompt',message:'DOMINION 기억 원본 UI 내용을 참고해 설명하세요'})});
  const d=await r.json();if(!r.ok||d.success!==true)throw Error('Native Pi recall prompt rejected: '+JSON.stringify(d));
 },recallSessionId);
 await waitUntil(()=>modelBodies.slice(beforeRecall).some(body=>body.includes('6F8AB1')),12000).catch(err=>{
  console.log('MEMORY_PROVIDER_DIAG',JSON.stringify({requestCount:modelBodies.length-beforeRecall,recent:modelBodies.slice(beforeRecall).map(x=>x.slice(-1600))}));
  throw err;
 });
 assert.ok(modelBodies.slice(beforeRecall).some(body=>body.includes('6F8AB1')),'Saved memory must reach the native Pi provider prompt');
 console.log('PASS stock Pi before_agent_start injects scoped saved memory into the actual provider request');

 await page.goto('http://127.0.0.1:4322/#/memory?view=harness');
 await page.getByLabel('대화 본문 검색').fill('STOCK_PI_BROWSER_OK');
 await page.getByRole('button',{name:'검색',exact:true}).click();
 await page.getByRole('link',{name:'원본 대화 열기',exact:true}).first().waitFor({timeout:30000});
 await page.goto('http://127.0.0.1:4322/#/extensions');
 await page.getByRole('button',{name:'SDK 확장',exact:true}).click();
 await page.getByRole('heading',{name:'Pi 확장 패키지',exact:true}).waitFor({timeout:30000});
 await page.getByLabel('Pi 패키지 소스').waitFor({timeout:30000});
 await page.screenshot({path:'artifacts/stock-pi-packages.png',fullPage:true});
 console.log('PASS real side-session creation, transcript search and package overview in original navigation');
 console.log('PASS DOMINION settings controls persist Code Mode and queue choices in stock Pi');
 console.log('PASS actual DOMINION native Pi frontend, Pi Web SSE, native model request, persisted transcript and screenshot');

 // Check every retained DOMINION settings route with the actual stock Pi backend.
 const pageErrors=[];
 page.on('pageerror',error=>pageErrors.push(String(error.message||error)));
 const routes=['home','capabilities','models','agents','memory','extensions','connections','activity','settings'];
 const routeProof=[];
 for(const route of routes){
  await page.goto('http://127.0.0.1:4322/#/'+route);
  await page.locator('.workspace-settings-content').waitFor({state:'visible',timeout:25000});
  await waitUntil(()=>page.locator('.workspace-settings-content').evaluate(node=>{
   const body=node.textContent||'';
   return body.trim().length>50&&!body.includes('화면 불러오는 중…')&&!body.includes('화면을 표시할 수 없습니다.');
  }),25000);
  routeProof.push({route,characters:(await page.locator('.workspace-settings-content').innerText()).length});
 }
 await page.goto('http://127.0.0.1:4322/#/chat');
 await page.locator('.page-chat textarea').first().waitFor({timeout:30000});
 await page.goto('http://127.0.0.1:4322/#/rooms');
 await page.locator('.page-rooms').waitFor({state:'visible',timeout:30000});
 assert.deepEqual(pageErrors,[],'Real DOMINION menu navigation threw an uncaught JS error');
 assert.equal(routeProof.length,9);
 await page.screenshot({path:'artifacts/stock-pi-all-settings-routes.png',fullPage:true});
 console.log('PASS 9 settings routes, chat and rooms on the original DOMINION React GUI:',JSON.stringify(routeProof));

}finally{await browser?.close();if(app&&app.exitCode===null){try{process.kill(process.platform==='win32'?app.pid:-app.pid,'SIGTERM')}catch{}}model.close();await rm(dir,{recursive:true,force:true}).catch(()=>{})}
