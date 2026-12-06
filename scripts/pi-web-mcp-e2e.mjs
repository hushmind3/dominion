import assert from 'node:assert/strict';
import {createServer} from 'node:http';
import {once} from 'node:events';
import {spawn,execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {mkdir,mkdtemp,writeFile,readFile,realpath,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve,relative,isAbsolute} from 'node:path';
import {chromium} from '../web/node_modules/playwright/index.mjs';
const dir=await mkdtemp(join(tmpdir(),'dominion-stock-e2e-'));
let app,browser,requests=0,toolCalls=0,toolVerified=false,pageVisits=0;
const modelTrace=[];
const marker='DOMINION_MCP_REAL_PAGE_7F31';
const model=createServer(async(req,res)=>{
 if(req.url==='/mcp-fixture'){pageVisits++;res.writeHead(200,{'content-type':'text/html; charset=utf-8'});res.end('<!doctype html><html><head><title>'+marker+'</title></head><body><h1>'+marker+'</h1></body></html>');return}
 if(!req.url.endsWith('/chat/completions')){res.writeHead(404);res.end();return}
 let body='';for await(const chunk of req)body+=chunk;requests++;
 const data=JSON.parse(body);
 const tool=data.tools?.find(t=>t.function?.name==='mcp__browser__browser_navigate');
 const result=(data.messages||[]).filter(m=>m.role==='tool').map(m=>JSON.stringify(m.content)).join('\n');
 modelTrace.push({request:requests,tools:(data.tools||[]).map(t=>t.function?.name),toolResult:result.slice(0,4000)});
 let frames;
 if(result.includes(marker)){toolVerified=true;frames=[[{role:'assistant',content:'STOCK_PI_MCP_OK'},null],[{},'stop']]}
 else if(tool&&toolCalls===0){toolCalls++;frames=[[{role:'assistant',tool_calls:[{index:0,id:'call_browser',type:'function',function:{name:tool.function.name,arguments:JSON.stringify({url:'http://127.0.0.1:'+model.address().port+'/mcp-fixture'})}}]},null],[{},'tool_calls']]}
 else {frames=[[{role:'assistant',content:'STOCK_PI_MCP_NOT_VERIFIED'},null],[{},'stop']]}
 res.writeHead(200,{'content-type':'text/event-stream'});
 for(const [delta,finish_reason] of frames)res.write('data: '+JSON.stringify({id:'stock',object:'chat.completion.chunk',created:1796200000,model:'fixture',choices:[{index:0,delta,finish_reason}]})+'\n\n');
 res.end('data: [DONE]\n\n');
});
try{
 model.listen(0,'127.0.0.1');await once(model,'listening');
 await writeFile(join(dir,'models.json'),JSON.stringify({providers:{fixture:{baseUrl:'http://127.0.0.1:'+model.address().port+'/v1',api:'openai-completions',apiKey:'fixture-local-only',models:[{id:'fixture',name:'Fixture',contextWindow:32000,maxTokens:2048,reasoning:false}]}}}));
 await writeFile(join(dir,'settings.json'),JSON.stringify({defaultProvider:'fixture',defaultModel:'fixture',codemode:{mode:'on'}}));
 // Install the exact upstream package outside the product and launch its actual
 // bin with Node, not a nested npx shell (CI previously reported package not found).
 const npm=process.env.npm_execpath;
 assert.ok(npm,'Run qualification via npm run test:stock:mcp');
 const dist=join(dir,'mcp-dist');
 await mkdir(dist,{recursive:true});
 await promisify(execFile)(process.execPath,[npm,'install','--prefix',dist,'--no-save','--no-package-lock','--no-audit','--no-fund','@playwright/mcp@0.0.79'],{timeout:120000,maxBuffer:4*1024*1024});
 const packageDir=await realpath(join(dist,'node_modules','@playwright','mcp'));
 const pkg=JSON.parse(await readFile(join(packageDir,'package.json'),'utf8'));
 assert.equal(pkg.name,'@playwright/mcp');assert.equal(pkg.version,'0.0.79');
 const bin=typeof pkg.bin==='string'?pkg.bin:pkg.bin?.['playwright-mcp'];
 assert.ok(typeof bin==='string'&&bin,'Published package has no playwright-mcp bin');
 const entry=await realpath(resolve(packageDir,bin));
 const rel=relative(packageDir,entry);
 assert.ok(rel&&!rel.startsWith('..')&&!isAbsolute(rel),'MCP bin escaped package directory');
 await promisify(execFile)(process.execPath,[entry,'--help'],{timeout:30000});
 // Only the test profile is configured; the shipping profile stays unchanged.
 await writeFile(join(dir,'mcp.json'),JSON.stringify({mcpServers:{browser:{command:process.execPath,args:[entry,'--headless','--browser','chrome','--isolated'],exposure:'direct'}}}));
 app=spawn(process.execPath,['scripts/start-dominion-pi-web.mjs'],{env:{...process.env,PI_CODING_AGENT_DIR:dir,PI_WEB_NO_OPEN:'1',DOMINION_PI_WEB_PORT:'30142'},stdio:'inherit',detached:process.platform!=='win32'});
 let ready=false;for(let i=0;i<120;i++){if(app.exitCode!==null)throw Error('launcher exited '+app.exitCode);try{if((await fetch('http://127.0.0.1:4322/pi-api/agent/running',{signal:AbortSignal.timeout(1500)})).ok){ready=true;break}}catch{}await new Promise(r=>setTimeout(r,1000))}
 assert.ok(ready);
 browser=await chromium.launch({headless:true,args:['--no-sandbox']});
 const page=await browser.newPage();
 await page.goto('http://127.0.0.1:4322');
 await page.locator('textarea').first().waitFor({timeout:30000});
 // Actual UI input -> native Pi RPC/SSE; never call the old Rust adapter.
 await page.getByRole('button',{name:'에이전트 실행',exact:true}).click();
 await page.getByRole('button',{name:'대화 상대 선택',exact:true}).click();
 await page.getByRole('button',{name:'Fixture',exact:true}).click({timeout:60000});
 const preflight=await page.evaluate(async()=>{const {piApi,piWorkspace}=await import('/src/pi-web.ts');return piApi('/api/mcp/test','POST',{scope:'global',name:'browser',cwd:await piWorkspace()})});assert.equal(preflight.result.state,'connected',JSON.stringify(preflight));assert.ok(preflight.result.tools.some(t=>t.name==='browser_navigate'&&t.exposure==='direct'));
 const sent=page.waitForRequest(req=>req.method()==='POST'&&/\/pi-api\/agent\/[^/]+$/.test(new URL(req.url()).pathname)&&req.postDataJSON()?.type==='prompt',{timeout:60000});
 await page.locator('textarea').first().fill("Navigate to the fixture page using browser MCP.");
 await page.locator('button.conversation-composer-send').click();
 const prompt=await sent;
 const id=decodeURIComponent(new URL(prompt.url()).pathname.split('/').at(-1));
 await page.getByText('STOCK_PI_MCP_OK',{exact:true}).first().waitFor({timeout:90000});
 const history=await page.evaluate(async id=>{return fetch('/pi-api/sessions/'+encodeURIComponent(id)+'?tail=1000').then(r=>r.json())},id);
 assert.ok(history.context.messages.some(m=>m.role==='assistant'&&JSON.stringify(m.content).includes('STOCK_PI_MCP_OK')));
 assert.ok(requests>0);
 assert.ok(modelTrace.some(x=>x.tools.includes('mcp__browser__browser_navigate')));assert.equal(toolCalls,1);assert.ok(pageVisits>=1);assert.ok(toolVerified);assert.ok(requests>=2);
 await page.goto('http://127.0.0.1:4322/#/chat?session='+encodeURIComponent(id));
 await page.getByText('STOCK_PI_MCP_OK',{exact:true}).first().waitFor({timeout:30000});
 await mkdir('artifacts',{recursive:true});await page.screenshot({path:'artifacts/stock-pi-mcp.png',fullPage:true});
 // Exercise the actual DOMINION settings controls, not direct API substitutes.
 await page.goto('http://127.0.0.1:4322/#/connections');
 await page.getByRole('button',{name:'MCP 서버',exact:true}).click();
 const card=page.locator('section').filter({has:page.getByRole('heading',{name:'MCP 서버 관리',exact:true})});
 await card.getByRole('button',{name:'연결 테스트',exact:true}).click({timeout:30000});
 await card.getByText('connected',{exact:true}).waitFor({timeout:30000});
 await card.getByText('browser_navigate · direct',{exact:true}).waitFor({timeout:30000});
 await card.getByRole('button',{name:'비활성화',exact:true}).click();
 await card.getByRole('button',{name:'활성화',exact:true}).waitFor({timeout:30000});
 const disabled=await page.evaluate(async()=>{const {piApi,piWorkspace}=await import('/src/pi-web.ts');return (await piApi('/api/mcp?cwd='+encodeURIComponent(await piWorkspace()))).servers.find(s=>s.name==='browser').enabled});
 assert.equal(disabled,false,'MCP toggle must persist in original Pi profile');
 await card.getByRole('button',{name:'활성화',exact:true}).click();
 await card.getByRole('button',{name:'비활성화',exact:true}).waitFor({timeout:30000});
 const enabled=await page.evaluate(async()=>{const {piApi,piWorkspace}=await import('/src/pi-web.ts');return (await piApi('/api/mcp?cwd='+encodeURIComponent(await piWorkspace()))).servers.find(s=>s.name==='browser').enabled});
 assert.equal(enabled,true);
 await page.screenshot({path:'artifacts/stock-pi-mcp-settings.png',fullPage:true});
 console.log('PASS stock Pi + Microsoft Playwright MCP real browser navigation, tool result, saved transcript and screenshot');
 console.log('PASS DOMINION MCP settings: actual connection test and persistent enable/disable');
}catch(error){console.error('MCP qualification failure (isolated fixture only):',JSON.stringify({requests,toolCalls,toolVerified,pageVisits,modelTrace}));throw error;}
finally{await browser?.close();if(app&&app.exitCode===null){try{process.kill(process.platform==='win32'?app.pid:-app.pid,'SIGTERM')}catch{}}model.close();await rm(dir,{recursive:true,force:true}).catch(()=>{})}
