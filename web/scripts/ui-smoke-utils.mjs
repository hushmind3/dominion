// Real Chromium smoke fixture for the React app, not a snapshot or no-op script.
// The network boundary is mocked; all DOM interactions use the shipped components.
import assert from 'node:assert/strict'
import {spawn} from 'node:child_process'
import {createServer} from 'node:net'
import {mkdir} from 'node:fs/promises'
import {fileURLToPath} from 'node:url'
import path from 'node:path'
import {chromium} from 'playwright'

const root=fileURLToPath(new URL('../',import.meta.url))
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms))
async function port() {
 const server=createServer()
 await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve))
 const n=server.address().port
 await new Promise(resolve=>server.close(resolve))
 return n
}
async function start() {
 const n=await port(),url='http://127.0.0.1:'+n
 const child=spawn(process.execPath,['node_modules/vite/bin/vite.js','--host','127.0.0.1','--port',String(n),'--strictPort'],{cwd:root,stdio:['ignore','pipe','pipe']})
 let logs=''
 for(const stream of [child.stdout,child.stderr])stream.on('data',data=>logs+=data.toString().slice(0,3000))
 for(let i=0;i<140;i++){
  if(child.exitCode!==null)throw Error('Vite exited: '+logs)
  try{const res=await fetch(url);if(res.ok)return{child,url,logs:()=>logs}}catch{}
  await sleep(150)
 }
 child.kill()
 throw Error('Vite did not start: '+logs)
}
function fixture() {
 const db={
  mcp:[{id:'mock-mcp',name:'Mock Test MCP',transport:'http',url:'https://example.invalid/mcp',enabled:true,env:{KEEP:'intact'}}],mcpSecrets:{},
  providers:[{id:'mock-local',name:'Test Local',kind:'ollama',model:'qwen-test',baseUrl:'http://127.0.0.1:11434/v1',enabled:true,local:true,toolMode:'native',auth:'none'}],
  agents:[{id:'test-persona',name:'Test Persona',description:'Mock persona',systemPrompt:'Be clear.',providerId:'mock-local',model:'qwen-test',enabled:true}],
  sessions:[{id:'recent-chat',title:'Recent Test Chat',providerId:'mock-local',model:'qwen-test',createdAt:'2026-11-23T00:00:00Z'}],
  memories:[{id:'memory-one',text:'Remember test choice',scope:'shared',status:'active',source:'user',retrievalEligible:true,createdAt:'2026-11-23T00:00:00Z'}],
  chatRequests:[],mcpWrites:[],providerWrites:[],memoryWrites:[],jobs:[],sdkRuns:[],
  skills:[],skillWrites:[],skillCatalog:[
   {id:'fixture-agent-skill',name:'contract-audit',description:'Audit contract requirements',
    source:'Agent Skills · 작업공간',ecosystem:'agent-skills',kind:'skill',installed:false}
  ],sdkWrites:[],plugins:[],pluginWrites:[],marketWrites:[],marketVersion:1,legacyMcp:true,extensionConfig:{servers:[]},extensionTools:false,
 }
 const marketId='01234567-89ab-4def-8123-456789abcdef'
 const manifest=()=>({name:'Independent fixture',description:'Generic SDK extension',version:String(db.marketVersion),image:'ghcr.io/example/fixture@sha256:'+String(db.marketVersion).repeat(64),network:true,port:8080})
 const ok=(route,value,status=200,headers={})=>route.fulfill({status,contentType:'application/json',body:JSON.stringify(value),headers})
 const handler=async route=>{
  const request=route.request(),method=request.method(),url=new URL(request.url()),p=url.pathname
  let body={}
  if(method!=='GET')try{body=request.postDataJSON()||{}}catch{}
  if(method==='POST'&&p==='/api/chat'){
   db.chatRequests.push(body)
   return route.fulfill({status:200,headers:{'Content-Type':'text/event-stream','Cache-Control':'no-cache'},body:'data: {"type":"owner_saved","messageId":"owner-fixture"}\n\ndata: {"type":"done"}\n\n'})
  }
  if(p==='/api/skill-catalog/import'&&method==='POST'){
   const source=db.skillCatalog.find(row=>row.id===body.id)
   if(!source)return ok(route,{error:'Unknown Skill'},404)
   const skill={id:'fixture-installed-'+body.id,name:source.name,description:source.description,
    instructions:'Audit contract requirements. Follow verified review steps.',
    enabled:false,status:'draft',source:'catalog'}
   db.skills.push(skill)
   source.installed=true
   db.skillWrites.push({method,path:p,body})
   return ok(route,skill)
  }
  if(p==='/api/skills'&&method==='POST'){
   const skill={...body,id:body.id||'fixture-created-'+(db.skills.length+1)}
   const at=db.skills.findIndex(row=>row.id===skill.id)
   if(at>=0)db.skills[at]=skill
   else db.skills.push(skill)
   db.skillWrites.push({method,path:p,body})
   return ok(route,skill)
  }
  if(method==='DELETE'&&p.startsWith('/api/skills/')){
   db.skills=db.skills.filter(row=>row.id!==p.split('/').at(-1))
   db.skillWrites.push({method,path:p,body})
   return ok(route,{ok:true})
  }
  if(p==='/api/mcp'&&method==='POST'){
   db.mcpWrites.push(body)
   const i=db.mcp.findIndex(row=>row.id===body.id)
   const {apiKey,...persisted}=body
    const saved={...persisted,id:body.id||'mock-mcp-'+db.mcp.length}
    if(apiKey)db.mcpSecrets[saved.id]=apiKey
   if(i>=0)db.mcp[i]=saved;else db.mcp.push(saved)
   return ok(route,saved)
  }
  if(p==='/api/sdk/runs'&&method==='POST'){
   db.sdkWrites.push({method,path:p,body})
   const run={id:'mock-native-'+(db.sdkRuns.length+1),instruction:body.instruction,algorithmId:body.algorithmId,status:'awaiting_approval',checkpoint:{rounds:1,toolCalls:0,pendingCall:{id:'sdk-call-'+(db.sdkRuns.length+1),name:'workspace_write',arguments:{path:'fixture-output.txt'}}}}
   db.sdkRuns.push(run)
   return ok(route,run,202)
  }
  const sdkAction=p.match(/^\/api\/sdk\/runs\/(mock-native-\d+)\/(approve|deny|cancel|resume|steer)$/)
  if(sdkAction&&method==='POST'){
   db.sdkWrites.push({method,path:p,body})
   const run=db.sdkRuns.find(x=>x.id===sdkAction[1])
   if(!run)return ok(route,{error:'Unknown SDK run'},404)
   if((sdkAction[2]==='approve'||sdkAction[2]==='deny')&&body.callId!==run.checkpoint?.pendingCall?.id)return ok(route,{error:'Wrong call ID'},409)
   if(sdkAction[2]==='approve'||sdkAction[2]==='deny')Object.assign(run,{status:sdkAction[2]==='deny'?'denied':'running',checkpoint:{...run.checkpoint,pendingCall:null}})
   if(sdkAction[2]==='cancel')run.status='cancelled'
   return ok(route,run)
  }
  if(p==='/api/jobs'&&method==='POST'){
   db.jobs.push(body)
   return ok(route,{id:'mock-job-'+db.jobs.length,kind:body.kind,status:'queued',input:body.input},202)
  }
  if(p==='/api/providers'&&method==='POST'){
   db.providerWrites.push(body)
   const saved={...body,id:body.id||'mock-local'}
   const i=db.providers.findIndex(row=>row.id===saved.id)
   if(i>=0)db.providers[i]=saved;else db.providers.push(saved)
   return ok(route,saved)
  }
  if(p==='/api/sessions'&&method==='POST'){
   const saved={...body,id:'new-chat',title:body.title||'New Chat'}
   db.sessions.push(saved)
   return ok(route,saved)
  }
  if(p==='/api/memories'&&method==='POST'){
   const saved={...body,id:'new-memory',retrievalEligible:true}
   db.memories.push(saved);db.memoryWrites.push(body);return ok(route,saved)
  }
  if(p==='/api/memories/memory-one/correct'&&method==='POST'){
   db.memoryWrites.push(body);db.memories[0]={...db.memories[0],text:body.text};return ok(route,db.memories[0])
  }
  if(p==='/api/plugins/managed'&&method==='POST'){
   db.pluginWrites.push({method,body})
   const saved={...body,state:'created',running:false,ports:[],exitCode:0,imageId:'sha256:fixture',requestedPort:body.port}
   db.plugins=db.plugins.filter(row=>row.id!==body.id).concat(saved)
   return ok(route,saved)
  }
  if(p.startsWith('/api/plugins/managed/'+marketId+'/')){
   const part=p.slice(('/api/plugins/managed/'+marketId+'/').length)
   if(part==='capabilities')return ok(route,{version:2,tools:true,events:false,configuration:true})
   if(part==='configuration'){
    if(method==='POST')db.extensionConfig=body.values
    return ok(route,{values:db.extensionConfig,schema:{type:'object',properties:{servers:{type:'array',title:'Server connections',titleKo:'서버 연결',maxItems:8,items:{type:'object',properties:{id:{type:'string',generated:true},name:{type:'string',title:'Connection name',titleKo:'연결 이름',default:'New server'},transport:{type:'string',title:'Connection type',titleKo:'연결 방식',enum:['http','stdio'],default:'http'},url:{type:'string',title:'Server URL',titleKo:'서버 주소',visibleWhen:{field:'transport',equals:'http'}},apiKey:{type:'string',format:'password',title:'API key',titleKo:'API 키'}}}}}}})
   }
   const tools=[{name:'echo',description:'Echo a value',schema:{type:'object'}}]
   if(part==='tools/discover')return ok(route,{tools,digest:'reviewed'})
   if(part==='tools'){if(method==='POST')db.extensionTools=body.enabled;return ok(route,{enabled:db.extensionTools,tools:db.extensionTools?tools:[]})}
  }
  const pluginMatch=p.match(/^\/api\/plugins\/managed\/([^/]+)(?:\/(start|stop|logs))?$/)
  if(pluginMatch){
   const plugin=db.plugins.find(row=>row.id===pluginMatch[1])
   if(!plugin)return ok(route,{error:'Missing plugin'},404)
   if(pluginMatch[2]==='logs')return ok(route,{stdout:'Voice fixture ready',stderr:'',truncated:false})
   db.pluginWrites.push({method,id:plugin.id,action:pluginMatch[2]})
   if(method==='DELETE'){Object.assign(plugin,{state:'retained',running:false});return ok(route,{removed:true,dataRetained:true,volume:'fixture-data'})}
   Object.assign(plugin,{state:pluginMatch[2]==='start'?'running':'exited',running:pluginMatch[2]==='start',ports:pluginMatch[2]==='start'&&plugin.requestedPort?[18780]:[]})
   return ok(route,plugin)
  }
  if(method==='POST'&&(p==='/api/plugins/market/install'||p==='/api/plugins/market/update')){
   db.marketWrites.push({path:p,body})
   const old=db.plugins.find(row=>row.id===marketId)
   if(p.endsWith('/update')&&(!old||old.running||old.imageId!==body.expectedImageId))return ok(route,{error:'Update conflict'},409)
   const m=manifest(),saved={id:marketId,name:m.name,image:m.image,network:m.network,requestedPort:m.port,state:'created',running:false,ports:[],exitCode:0,imageId:'sha256:'+String(db.marketVersion).repeat(64)}
   db.plugins=db.plugins.filter(row=>row.id!==marketId).concat(saved)
   return ok(route,saved)
  }
  if(method!=='GET')return ok(route,{ok:true})
  if(p==='/api/health'||p==='/api/status')return ok(route,{ok:true,status:'running',engine:'mock'})
  if(p==='/api/sessions')return ok(route,db.sessions)
  if(/^\/api\/sessions\/[^/]+\/messages$/.test(p))return ok(route,[])
  if(p==='/api/providers')return ok(route,db.providers)
  if(/^\/api\/providers\/[^/]+\/models$/.test(p))return ok(route,[{id:'qwen-test',name:'qwen-test',isDefault:true}])
  if(p==='/api/providers/catalog')return ok(route,{providers:[]})
  if(p==='/api/capabilities')return ok(route,{items:[{id:'web_search',name:'Web Search',description:'Search current web information',namespace:'builtin',available:true},{id:'file_read',name:'Read File',description:'Read workspace files',namespace:'builtin',available:true}]})
  if(p==='/api/agents')return ok(route,db.agents)
  if(p==='/api/memories')return ok(route,db.memories)
  if(p==='/api/mcp/runtime')return ok(route,{available:db.legacyMcp,legacy:true})
  if(p==='/api/mcp')return ok(route,db.mcp)
  if(p==='/api/mcp/discover')return ok(route,db.mcp.filter(row=>row.enabled!==false).map(row=>({mcpId:row.id,server:row.name,name:'mcp__mock__search',description:'Mock plugin search'})))
  if(p==='/api/mcp/presets')return ok(route,[])
  if(p==='/api/mcp/catalog')return ok(route,[{name:'Parallel MCP 2.0',description:'2026 web search and fetching',url:'https://mcp.parallel.ai/mcp'}])
  if(p==='/api/plugins/managed')return ok(route,{available:true,items:db.plugins})
  if(p==='/api/plugins/market')return ok(route,{items:[url.searchParams.get('q')==='independent'?{repository:'example/fixture',sourceRef:'plugins',name:'Independent fixture',indexed:true,description:'Generic SDK extension',url:'https://github.com/example/fixture',detailsLoaded:false}:{repository:'example/fixture',description:'Fixture extension',stars:12,url:'https://github.com/example/fixture',detailsLoaded:false}],errors:[]})
  if(p==='/api/plugins/market/details'){
   const card={repository:'example/fixture',description:'Fixture extension',stars:12,url:'https://github.com/example/fixture',detailsLoaded:true,sourceDownload:'https://github.com/example/fixture/archive/abc.zip',assets:[{name:'fixture.zip',url:'https://github.com/example/fixture/releases/download/v1/fixture.zip',size:1234}]}
   if(url.searchParams.get('sourceRef')==='plugins')return ok(route,{...card,sourceRef:'plugins',installId:marketId,manifest:manifest(),commit:String(db.marketVersion).repeat(40),manifestDigest:String(db.marketVersion).repeat(64)})
   return ok(route,card)
  }
  if(p==='/api/plugins/search')return ok(route,{items:[{id:'npm:voice-fixture',source:'npm',name:'voice-fixture',kind:'package',version:'1.0.0',description:'Voice fixture',license:'MIT',url:'https://www.npmjs.com/package/voice-fixture',compatibility:'unverified'}],errors:[],pypiMode:'exact_name',searchOnly:true})
  if(p==='/api/skill-catalog')return ok(route,{items:db.skillCatalog,total:db.skillCatalog.length,updatedAt:''})
  if(p==='/api/skills')return ok(route,db.skills)
  if(p==='/api/model-library/runtime')return ok(route,{status:'idle'})
  if(p==='/api/extensions/runtime')return ok(route,{enabled:{},configured:{}})
  if(p==='/api/policy')return ok(route,{id:'default',autoApprove:[],autoApproveAll:false,autoApproveMcp:false})
  if(p==='/api/sdk/runs')return ok(route,db.sdkRuns)
  if(/^\/api\/sdk\/runs\/mock-native-\d+$/.test(p))return ok(route,db.sdkRuns.find(row=>row.id===p.split('/').at(-1))||{error:'Unknown SDK run'})
  if(p==='/api/jobs')return ok(route,db.jobs)
  if(/^\/api\/(sessions|agents|rooms|mcp|skills|jobs|channels|approvals|memories|executions|activities)(\/|$)/.test(p))return ok(route,[])
  return ok(route,{})
 }
 return {db,handler}
}
export async function withBrowser(name,callback,viewports=[{width:1280,height:800}]){
 const server=await start()
 let browser
 try {
  browser=await chromium.launch({headless:true,args:['--no-sandbox']})
  for(const viewport of viewports){
   const context=await browser.newContext({viewport})
   const {db,handler}=fixture()
   // Intercept only backend /api requests. A broad **/api/** glob also
   // intercepts Vite frontend modules under /src/api/, replacing JS with JSON.
   await context.route(url=>new URL(url).pathname.startsWith('/api/'),handler)
   const page=await context.newPage(),errors=[],networkErrors=[],consoleErrors=[]
   page.on('pageerror',error=>errors.push(error.message))
   page.on('console',message=>{if(message.type()==='error')consoleErrors.push(message.text())})
   page.on('requestfailed',request=>networkErrors.push(request.url()+': '+request.failure()?.errorText))
   page.on('response',response=>{if(response.status()>=400)networkErrors.push(response.status()+' '+response.url())})
   try{
    try{
     await callback({page,db,url:server.url,viewport})
     assert.deepEqual(errors,[],name+': unexpected React page errors')
     console.log('PASS '+name+' '+viewport.width+'px')
    }catch(error){
     console.error('FAIL '+name+' '+viewport.width+'px: '+String(error))
     console.error('URL: '+page.url())
     console.error('PAGE ERRORS: '+JSON.stringify(errors.slice(-10)))
     console.error('CONSOLE ERRORS: '+JSON.stringify(consoleErrors.slice(-12)))
     console.error('NETWORK FAILURES: '+JSON.stringify(networkErrors.slice(-12)))
     console.error('ROOT HTML: '+(await page.locator('#root').innerHTML().catch(()=>'NOT_FOUND')).slice(0,1200))
     console.error('DOCUMENT: '+(await page.content().catch(()=>'' )).slice(0,1100))
     console.error('BODY: '+(await page.locator('body').innerText().catch(()=>'' )).slice(0,2000))
     console.error('VITE: '+server.logs().slice(-1500))
     throw error
    }finally{
     const folder=path.join(root,'artifacts',name)
     await mkdir(folder,{recursive:true})
     await page.screenshot({path:path.join(folder,viewport.width+'.png'),animations:'disabled'}).catch(()=>{})
    }
   }finally{await context.close()}
  }
 }finally{if(browser)await browser.close();server.child.kill('SIGTERM')}
}
export {assert}
