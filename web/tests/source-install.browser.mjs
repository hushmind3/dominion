// Actual built source, empty SQLite/vault and a loopback protocol fixture.
// Model output is scripted: this verifies transport/UI, not model quality.
import assert from 'node:assert/strict'
import {spawn} from 'node:child_process'
import {once} from 'node:events'
import {mkdtemp,mkdir,writeFile} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {createServer} from 'node:http'
import {resolve,join} from 'node:path'
import {fileURLToPath} from 'node:url'
import {chromium} from 'playwright'

const root=fileURLToPath(new URL('../../',import.meta.url))
const results=resolve(root,'web/test-results/source-install')
await mkdir(results,{recursive:true})
const scratch=await mkdtemp(join(tmpdir(),'DOMINION 새 설치 '))
const workspace=join(scratch,'작업 공간'),data=join(scratch,'data')
await mkdir(workspace)
const model='source-fixture',reply='새 설치 대화 연결 확인'
const requests=[]
let searches=0
const fixture=createServer(async(req,res)=>{
 if(req.url==='/search'){searches++;res.writeHead(200,{'content-type':'text/html'});res.end('<a class="result__a" href="https://www.rust-lang.org/">Rust 공식 홈페이지</a>');return}
 if(req.url==='/v1/models'){
  res.writeHead(200,{'content-type':'application/json'})
  res.end(JSON.stringify({data:[{id:model,object:'model',context_length:262144}]}));return
 }
 if(req.url!=='/v1/chat/completions'){res.writeHead(404);res.end();return}
 let raw='';for await(const chunk of req)raw+=chunk
 const body=JSON.parse(raw);requests.push(body)
 const searchTurn=body.messages?.some(row=>row.role==='user'&&String(row.content).includes('Rust 공식 홈페이지 검색'))
 if(searchTurn&&body.stream&&!body.messages.some(row=>row.role==='tool')){
  res.writeHead(200,{'content-type':'text/event-stream'})
  res.end('data: '+JSON.stringify({choices:[{delta:{tool_calls:[{index:0,id:'native-search',type:'function',function:{name:'web_search',arguments:JSON.stringify({query:'Rust 공식 홈페이지'})}}]},finish_reason:'tool_calls'}],usage:{prompt_tokens:80,completion_tokens:16,total_tokens:96}})+'\n\ndata: [DONE]\n\n');return
 }
 if(body.stream){
  res.writeHead(200,{'content-type':'text/event-stream'})
  res.end('data: '+JSON.stringify({choices:[{delta:{content:reply},finish_reason:null}]})+'\n\ndata: '+JSON.stringify({choices:[{delta:{},finish_reason:'stop'}],usage:{prompt_tokens:40,completion_tokens:12,total_tokens:52}})+'\n\ndata: [DONE]\n\n')
 }else{
  res.writeHead(200,{'content-type':'application/json'})
  res.end(JSON.stringify({choices:[{message:{role:'assistant',content:reply},finish_reason:'stop'}],usage:{prompt_tokens:40,completion_tokens:12,total_tokens:52}}))
 }
})
fixture.listen(0,'127.0.0.1');await once(fixture,'listening')
const env={...process.env,DOMINION_HOME:scratch,DOMINION_PORT:'0',DOMINION_DATA:data,
 DOMINION_WORKSPACE:workspace,DOMINION_WEB:resolve(root,'web/dist'),DOMINION_NO_REEXEC:'1',DOMINION_WEB_SEARCH_TEST_ENDPOINT:'http://127.0.0.1:'+fixture.address().port+'/search',
 DOMINION_KEYCHAIN_SERVICE:'kr.dominion.desktop.e2e.source-install'}
for(const key of ['DOMINION_ADMIN_TOKEN','DOMINION_DESKTOP_PARENT','DOMINION_SHELL_SANDBOX'])delete env[key]
const binary=resolve(root,'target/debug/dominion'+(process.platform==='win32'?'.exe':''))
let child,base='',logs='',browser,page
const errors=[]
const delay=ms=>new Promise(resolve=>setTimeout(resolve,ms))
async function waitFor(fn,label){
 const end=Date.now()+20000
 while(Date.now()<end){if(await fn())return;await delay(100)}
 throw Error('확인 시간 초과: '+label)
}
async function api(path,body){
 const response=await fetch(base+path,{...(body===undefined?{}:{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(body)}),signal:AbortSignal.timeout(10000)})
 const value=await response.json();assert.ok(response.ok,path+': '+JSON.stringify(value));return value
}
function start(){
 base='';let launchError
 child=spawn(binary,[],{cwd:scratch,env,stdio:['ignore','pipe','pipe']})
 child.on('error',error=>{launchError=error})
 child.stdout.on('data',chunk=>{logs+=chunk;const match=String(chunk).match(/listening on (http:\/\/127\.0\.0\.1:\d+)/);if(match)base=match[1]})
 child.stderr.on('data',chunk=>{logs+=chunk})
 return waitFor(async()=>{if(launchError)throw launchError;if(child.exitCode!==null)throw Error(logs);return base&&(await fetch(base+'/api/health')).ok},'새 데이터로 서버 실행')
}
async function stop(){
 if(child&&child.exitCode===null&&child.signalCode===null){
  const ended=once(child,'exit');child.kill('SIGTERM');await Promise.race([ended,delay(3000)])
  if(child.exitCode===null&&child.signalCode===null){child.kill('SIGKILL');await ended}
 }
}
try{
 await start()
 assert.deepEqual(await api('/api/providers'),[],'기존 모델 설정을 가져오면 안 됨')
 assert.deepEqual(await api('/api/sessions'),[],'기존 대화 DB를 가져오면 안 됨')
 browser=await chromium.launch({headless:true})
 page=await browser.newPage({viewport:{width:1440,height:1000}})
 page.setDefaultTimeout(15000);page.on('pageerror',error=>errors.push(error.message))
 await page.addInitScript(()=>localStorage.setItem('dominion.locale','ko'))
 await page.goto(base)
 await page.locator('textarea.conversation-composer-input').waitFor()
 await page.screenshot({path:join(results,'01-first-run-desktop.png'),fullPage:true})
 const provider=await api('/api/providers',{name:'검증용 로컬 모델',kind:'openai',baseUrl:'http://127.0.0.1:'+fixture.address().port+'/v1',model,enabled:true,local:true,toolMode:'native'})
 assert.equal(provider.hasKey,false)
 assert.equal((await api('/api/providers/'+provider.id+'/test',{})).ok,true,'키가 필요 없는 로컬 제공자 연결 검사')
 await page.reload()
 await page.getByLabel('모델 제공자',{exact:true}).selectOption(provider.id)
 await page.getByRole('button',{name:'모델 선택',exact:true}).click()
 await page.getByRole('option').filter({hasText:model}).click()
 assert.equal((await api('/api/providers')).find(row=>row.id===provider.id).observedModelCapabilities[model].contextTokens,262144)
 await page.locator('textarea.conversation-composer-input').fill('안녕하세요')
 await page.locator('button.conversation-composer-send[type=submit]').click()
 await page.locator('[data-message-role=assistant]').filter({hasText:reply}).waitFor()
 const sessions=await api('/api/sessions');assert.equal(sessions.length,1)
 const sessionId=sessions[0].id
 await page.locator('textarea.conversation-composer-input').fill('같은 대화에서 이어서 답해줘')
 await page.locator('button.conversation-composer-send[type=submit]').click()
 await waitFor(async()=>(await api('/api/sessions/'+sessionId+'/messages')).filter(row=>row.role==='assistant'&&row.content===reply).length===2,'같은 세션의 두 번째 응답')
 assert.equal((await api('/api/sessions')).length,1)
 const chatRequests=requests.filter(body=>body.stream)
 assert.equal(chatRequests.length,2)
 assert.ok(chatRequests[1].messages.some(row=>row.role==='assistant'&&row.content===reply))
 assert.ok(!chatRequests[0].tools?.length,'인사에 도구 목록을 보내면 안 됨')
 assert.deepEqual(chatRequests[1].tools.map(tool=>tool.function.name),['dominion_tool_search','dominion_tool_call'],'자동 모드의 낯선 표현도 작은 기능 검색을 유지해야 함')
 await page.locator('textarea.conversation-composer-input').fill('Rust 공식 홈페이지 검색해서 알려줘')
 await page.locator('button.conversation-composer-send[type=submit]').click()
 await waitFor(async()=>(await api('/api/sessions/'+sessionId+'/messages')).filter(row=>row.role==='assistant'&&row.content===reply).length===3,'에이전트 선택 없이 자연어 검색 실행')
 assert.equal(searches,1,'불필요한 탐색 없이 실제 검색 한 번으로 끝내야 함')
 const searchCalls=requests.filter(body=>body.stream).slice(2)
 assert.equal(searchCalls.length,1,'명시적 검색은 선행 검색 뒤 답변 모델 한 번으로 끝내야 함')
 assert.deepEqual(searchCalls[0].tools.map(tool=>tool.function.name),['dominion_tool_search','dominion_tool_call','web_search','http_fetch'],'같은 세션의 기존 기능 순서를 유지하고 필요한 검색 기능만 추가')
 assert.ok(searchCalls[0].messages.some(row=>row.role==='tool'&&row.content.includes('https://www.rust-lang.org/')))
 // A persisted tool prelude can arrive before the final assistant row.
 // Inspect the completed grouped answer, not the in-flight activity placeholder.
 const searchAnswer=page.locator('[data-message-role=assistant]').filter({hasText:reply}).filter({has:page.locator('[data-tool-activity]')})
 await searchAnswer.waitFor()
 const activity=searchAnswer.locator('[data-tool-activity]')
 await activity.waitFor();assert.equal(await activity.getAttribute('open'),null,'도구 과정은 기본으로 접혀 있어야 함')
 assert.ok((await activity.boundingBox()).height<=48,'도구 과정이 답변을 밀어내는 큰 카드면 안 됨')
 await activity.locator('summary').click()
 await activity.getByText('인터넷 검색',{exact:true}).waitFor()
 await activity.locator('summary').click()
 // Usage must fit a narrow window even when expanded inside the message actions.
 const closeHistory=page.getByRole('button',{name:'대화 목록 접기',exact:true}).filter({visible:true})
 if(await closeHistory.count())await closeHistory.click()
 await page.setViewportSize({width:390,height:844})
 const usage=page.locator('[data-execution-insights]').last()
 await usage.getByRole('button',{name:'사용량·작업 내역',exact:true}).click()
 await usage.getByText('모델별 사용량',{exact:true}).waitFor()
 assert.equal(await usage.getByText('하네스 판단과 복구 기록',{exact:true}).count(),0,'사용량 조회가 내부 진단까지 펼치면 안 됨')
 const fit=await usage.evaluate(element=>({width:element.getBoundingClientRect().width,parent:element.parentElement.getBoundingClientRect().width,scroll:element.scrollWidth,client:element.clientWidth}))
 assert.ok(fit.width<=fit.parent+1&&fit.scroll<=fit.client+1,'펼친 사용량이 좁은 대화 본문에서 가로로 넘치면 안 됨: '+JSON.stringify(fit))
 await usage.getByRole('button',{name:'사용량·작업 내역',exact:true}).click()
 await page.setViewportSize({width:1440,height:1000})
 console.log(JSON.stringify({wireMetrics:{plainChatCalls:chatRequests.length,plainChatTools:chatRequests.map(body=>body.tools?.length||0),searchModelCalls:searchCalls.length,searchTools:searchCalls[0].tools.length,searchRequests:searches,searchRequestBytes:Buffer.byteLength(JSON.stringify(searchCalls[0]))}}))
 await page.screenshot({path:join(results,'02-chat-desktop.png'),fullPage:true})
 for(const width of [1440,1280]){
  await page.setViewportSize({width,height:1000})
  for(const route of ['connections','rooms','chat']){
   await page.goto(base+'/#/'+route+(route==='chat'?'?session='+sessionId:''))
   if(route==='chat')await page.locator('textarea.conversation-composer-input').waitFor()
   else if(route==='connections')await page.getByRole('dialog',{name:'설정',exact:true}).waitFor()
   else await page.locator('.rooms-app').waitFor()
   await page.screenshot({path:join(results,route+'-'+width+'.png'),fullPage:true})
  }
 }
 await stop();await start()
 assert.equal((await api('/api/sessions')).length,1)
 assert.equal((await api('/api/sessions/'+sessionId+'/messages')).filter(row=>row.role==='assistant'&&row.content===reply).length,3)
 assert.deepEqual(errors,[],'브라우저 실행 오류')
 console.log('통과: 새 데이터 기동, 키 없는 모델 연결, 실제 HTTP/SSE 대화, 같은 세션 유지, 재시작 복원, PC·Mac 데스크톱 메뉴')
}catch(error){
 console.log(JSON.stringify({requestEvidence:requests.map(body=>({stream:body.stream,
  tools:body.tools?.map(tool=>tool.function.name),roles:body.messages?.map(row=>row.role),
  system:String(body.messages?.[0]?.content||'').slice(0,100),
  lastUser:body.messages?.findLast(row=>row.role==='user')?.content}))}))
 if(page)await page.screenshot({path:join(results,'failure.png'),fullPage:true}).catch(()=>{})
 throw error
}finally{
 await browser?.close();await stop();fixture.closeAllConnections();fixture.close()
 await writeFile(join(results,'server.log'),logs)
 await writeFile(join(results,'fixture-requests.json'),JSON.stringify(requests))
 await writeFile(join(results,'browser-errors.json'),JSON.stringify(errors))
}
