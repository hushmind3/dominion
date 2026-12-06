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
 const modelPicker=page.getByLabel('Pi 모델',{exact:true});
 await modelPicker.locator('option[value="fixture:fixture"]').waitFor({state:'attached',timeout:60000});
 await modelPicker.selectOption('fixture:fixture');
 await page.getByLabel('Pi 도구 사용',{exact:true}).selectOption('none');
 const sent=page.waitForRequest(req=>req.method()==='POST'&&/\/pi-api\/agent\/[^/]+$/.test(new URL(req.url()).pathname)&&req.postDataJSON()?.type==='prompt',{timeout:60000});
 await page.getByLabel('메시지',{exact:true}).fill("Say hello");
 await page.getByRole('button',{name:'보내기',exact:true}).click();
 const prompt=await sent;
 const id=decodeURIComponent(new URL(prompt.url()).pathname.split('/').at(-1));
 await page.getByText('STOCK_PI_BROWSER_OK',{exact:true}).first().waitFor({timeout:90000});
 const history=await page.evaluate(async id=>{const {getSession}=await import('/src/features/pi/client.ts');return getSession(id)},id);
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
 console.log('PASS DOMINION settings controls persist Code Mode and queue choices in stock Pi');
 console.log('PASS actual DOMINION native Pi frontend, Pi Web SSE, native model request, persisted transcript and screenshot');
}finally{await browser?.close();if(app&&app.exitCode===null){try{process.kill(process.platform==='win32'?app.pid:-app.pid,'SIGTERM')}catch{}}model.close();await rm(dir,{recursive:true,force:true}).catch(()=>{})}
