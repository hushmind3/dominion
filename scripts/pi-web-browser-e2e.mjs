import assert from 'node:assert/strict';
import {createServer} from 'node:http';
import {once} from 'node:events';
import {spawn} from 'node:child_process';
import {mkdir,mkdtemp,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {chromium} from '../web/node_modules/playwright/index.mjs';
const dir=await mkdtemp(join(tmpdir(),'dominion-stock-e2e-'));
let app,browser,requests=0;
const model=createServer(async(req,res)=>{
 if(!req.url.endsWith('/chat/completions')){res.writeHead(404);res.end();return}
 for await(const _ of req){}requests++;
 res.writeHead(200,{'content-type':'text/event-stream'});
 for(const [delta,finish_reason] of [[{role:'assistant',content:'STOCK_PI_BROWSER_OK'},null],[{},'stop']])res.write('data: '+JSON.stringify({id:'stock',object:'chat.completion.chunk',created:1796200000,model:'fixture',choices:[{index:0,delta,finish_reason}]})+'\n\n');
 res.end('data: [DONE]\n\n');
});
try{
 model.listen(0,'127.0.0.1');await once(model,'listening');
 await writeFile(join(dir,'models.json'),JSON.stringify({providers:{fixture:{baseUrl:'http://127.0.0.1:'+model.address().port+'/v1',api:'openai-completions',apiKey:'fixture-local-only',models:[{id:'fixture',name:'Fixture',contextWindow:32000,maxTokens:2048,reasoning:false}]}}}));
 await writeFile(join(dir,'settings.json'),JSON.stringify({defaultProvider:'fixture',defaultModel:'fixture'}));
 app=spawn(process.execPath,['scripts/start-dominion-pi-web.mjs'],{env:{...process.env,PI_CODING_AGENT_DIR:dir,PI_WEB_NO_OPEN:'1',DOMINION_PI_WEB_PORT:'30142'},stdio:'inherit',detached:process.platform!=='win32'});
 let ready=false;for(let i=0;i<120;i++){if(app.exitCode!==null)throw Error('launcher exited '+app.exitCode);try{if((await fetch('http://127.0.0.1:4322/pi-api/agent/running',{signal:AbortSignal.timeout(1500)})).ok){ready=true;break}}catch{}await new Promise(r=>setTimeout(r,1000))}
 assert.ok(ready);
 browser=await chromium.launch({headless:true,args:['--no-sandbox']});
 const page=await browser.newPage();
 await page.goto('http://127.0.0.1:4322');
 await page.locator('textarea').first().waitFor({timeout:30000});
 // Actual UI input -> native Pi RPC/SSE; never call the old Rust adapter.
 await page.getByRole('button',{name:'일반 대화',exact:true}).click();
 await page.getByRole('button',{name:'대화 상대 선택',exact:true}).click();
 await page.getByRole('button',{name:'Fixture',exact:true}).click({timeout:60000});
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
 await page.waitForFunction(async()=>{const {piApi}=await import('/src/pi-web.ts');return (await piApi('/api/tools/settings')).codemode==='always'});
 await mode.selectOption('automatic');
 await page.waitForFunction(async()=>{const {piApi}=await import('/src/pi-web.ts');return (await piApi('/api/tools/settings')).codemode==='automatic'});
 const queue=page.getByLabel('후속 요청 처리',{exact:true});
 await queue.selectOption('all');
 await page.waitForFunction(async()=>{const {piApi}=await import('/src/pi-web.ts');return (await piApi('/api/queue-modes')).followUpMode==='all'});
 await queue.selectOption('one-at-a-time');
 await page.waitForFunction(async()=>{const {piApi}=await import('/src/pi-web.ts');return (await piApi('/api/queue-modes')).followUpMode==='one-at-a-time'});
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
 console.log('PI_ROOM_ROUTING_EVIDENCE',JSON.stringify({roomId:roomCreated.id,roomAgents:roomCreated.agentIds,roomMode:roomCreated.routingMode,submittedMessage:group.message?.content,jobStatus:group.job.status,jobSpeakers:group.job.speakers,jobRequest:group.job.request}));
 assert.ok(Array.isArray(group.job.speakers)&&group.job.speakers.length>0,'No Pi room speakers were planned: '+JSON.stringify(group.job));
 await page.waitForFunction(async id=>{const j=await fetch('/product-api/jobs/'+id).then(r=>r.json());if(['needs_review','failed','cancelled'].includes(j.status))throw Error(j.error);return j.status==='completed'},group.job.id,{timeout:90000});
 const groupRows=await page.evaluate(id=>fetch('/product-api/rooms/'+id+'/messages').then(r=>r.json()),roomCreated.id);
 const [finishedJob,finishedRoom]=await Promise.all([
  page.evaluate(id=>fetch('/product-api/jobs/'+id).then(r=>r.json()),group.job.id),
  page.evaluate(id=>fetch('/product-api/rooms/'+id+'/state').then(r=>r.json()),roomCreated.id)
 ]);
 const nativeRoomSessions=Object.values(finishedRoom.room?.nativeSessions||{});
 const nativeReplies=[];
 for(const nativeId of nativeRoomSessions){
  const snapshot=await page.evaluate(id=>fetch('/pi-api/sessions/'+encodeURIComponent(id)+'?tail=1000').then(r=>r.json()),nativeId);
  nativeReplies.push({id:nativeId,entries:snapshot.context?.messages?.map(m=>({role:m.role,text:JSON.stringify(m.content).slice(-600),stopReason:m.stopReason}))});
 }
 console.log('PI_ROOM_RESULT_EVIDENCE',JSON.stringify({status:finishedJob.status,steps:finishedJob.stepIndex,speakers:finishedJob.speakers,executions:finishedJob.executions,roomNativeSessions:finishedRoom.room?.nativeSessions,rows:groupRows.map(m=>({role:m.role,content:m.content})),nativeReplies}));

 assert.equal(groupRows.filter(m=>m.role==='assistant').length,roomCreated.agentIds.length);
 for(const m of groupRows.filter(m=>m.role==='assistant')){
  const transcript=await page.evaluate(id=>fetch('/pi-api/sessions/'+encodeURIComponent(id)+'?tail=1000').then(r=>r.json()),m.metadata.nativeSessionId);
  assert.ok(transcript.context.messages.some(x=>x.role==='assistant'&&JSON.stringify(x.content).includes(m.content)));
 }
 await page.getByText('STOCK_PI_BROWSER_OK',{exact:true}).first().waitFor({timeout:30000});
 await page.screenshot({path:'artifacts/stock-pi-original-group.png',fullPage:true});
 const scheduled=await page.evaluate(async cwd=>{const r=await fetch('/product-api/jobs',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({kind:'prompt',runAt:new Date(Date.now()+3000).toISOString(),input:{prompt:'Scheduled fixture job',workspaceDir:cwd,providerId:'fixture',model:'fixture',toolsEnabled:false}})});const d=await r.json();if(!r.ok)throw Error(d.error);return d},roomCreated.cwd);
 assert.equal(scheduled.status,'queued');
 await page.waitForFunction(async id=>{const j=await fetch('/product-api/jobs/'+id).then(r=>r.json());if(j.status==='needs_review')throw Error(j.error);return j.status==='completed'&&j.result.text==='STOCK_PI_BROWSER_OK'},scheduled.id,{timeout:90000});
 console.log('PASS original group composer -> native Pi participant sessions, real scheduled prompt and persisted replies');
 await page.goto('http://127.0.0.1:4322/#/memory');
 await page.locator('textarea').first().waitFor({timeout:30000});
 // Owner-created fact via original branch2 memory form, not a synthetic UI response.
 await page.locator('textarea').first().fill('DOMINION 기억 원본 UI 테스트');
 const memoryResponse=page.waitForResponse(res=>res.request().method()==='POST'&&new URL(res.url()).pathname==='/product-api/memories');
 await page.getByRole('button',{name:'저장',exact:true}).first().click();
 const savedMemory=await (await memoryResponse).json();
 assert.equal(savedMemory.text,'DOMINION 기억 원본 UI 테스트');
 await page.getByText(savedMemory.text,{exact:true}).first().waitFor({timeout:30000});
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
}finally{await browser?.close();if(app&&app.exitCode===null){try{process.kill(process.platform==='win32'?app.pid:-app.pid,'SIGTERM')}catch{}}model.close();await rm(dir,{recursive:true,force:true}).catch(()=>{})}
