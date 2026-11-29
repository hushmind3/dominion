// Browser contract test of extension store. HTTP fixtures exercise UI only;
// the real Rust API/process lifecycle is separately covered by tests/e2e.
import assert from 'node:assert/strict'
import {spawn} from 'node:child_process'
import {fileURLToPath} from 'node:url'
import {dirname,resolve} from 'node:path'
import {chromium} from 'playwright'

const root=resolve(dirname(fileURLToPath(import.meta.url)),'..')
const origin='http://127.0.0.1:5196'
const server=spawn(process.execPath,[resolve(root,'node_modules/vite/bin/vite.js'),'--host','127.0.0.1','--port','5196','--strictPort'],{cwd:root,stdio:['ignore','pipe','pipe']})
let logs='',browser
for(const stream of [server.stdout,server.stderr])stream.on('data',data=>logs=(logs+data.toString()).slice(-3000))
async function ready(){
 for(let i=0;i<75;i++){
  if(server.exitCode!==null)throw Error('Vite quit: '+logs)
  try{if((await fetch(origin)).ok)return}catch{}
  await new Promise(done=>setTimeout(done,200))
 }
 throw Error('Vite did not start: '+logs)
}
try{
 await ready()
 browser=await chromium.launch({headless:true})
 const page=await browser.newPage({viewport:{width:1280,height:800},locale:'ko-KR'})
 const errors=[],calls=[]
 page.on('pageerror',e=>errors.push(e.message))
 const source='https://example.invalid/catalog.json'
 const manifest={sdkVersion:1,id:'fixture',name:'문서 도우미',version:'1.0.0',description:'문서 처리 도구',runtime:'python',artifact:{url:'https://example.invalid/entry.py',sha256:'a'.repeat(64)},tools:[{name:'echo',description:'Echo text',parameters:{type:'object'}}]}
 const entry={manifest,source,revision:'aaaa1111bbbb',compatible:true}
 const updated={...entry,manifest:{...manifest,version:'2.0.0'},revision:'bbbb2222cccc'}
 let installed=[],registries={urls:[source],githubDiscovery:false}
 const catalogSkill={id:'fixture.catalog.skill',name:'새로운 마켓 스킬',description:'스킬 마켓에서 가져오는 기능',source:'https://example.invalid/skill'}
 let savedSkills=[{id:'fixture.owned.skill',name:'설치된 작업 스킬',instructions:'작업을 수행하는 로컬 지침',enabled:true,source:'local'}]
 const catalogMcp={name:'새 MCP 서버',description:'패키지 설치 동의 테스트',packageName:'example-mcp',packageVersion:'1.2.3'}
 let mcpInstalls=[]
 let mcpServers=[{name:'연결된 MCP 서버',description:'설치 상태 검증',enabled:true}]
 let hostPlugins=[{id:'fixture.plugin',name:'설치된 테스트 플러그인',description:'제거 동의 테스트',installed:true,enabled:true,removable:true}]
 const registryReads={plugins:0,mcp:0,skills:0}
 await page.route(url=>new URL(url).pathname.startsWith('/api/'),async route=>{
  const req=route.request(),url=new URL(req.url()),path=url.pathname,method=req.method()
  if(path==='/api/events'){await route.fulfill({status:200,contentType:'text/event-stream',body:': fixture\n\n'});return}
  let body=[]
  if(path==='/api/health')body={branch:'branch2',commit:'extension-store-fixture'}
  else if(path==='/api/status')body={jobs:0,providers:0,agents:0}
  else if(path==='/api/settings/owner-profile')body={id:'owner',name:'나'}
  else if(path==='/api/policy'||path.startsWith('/api/settings/'))body={}
  else if(path==='/api/model-library/runtime')body={status:'idle'}
  else if(path==='/api/activity/teams')body={teams:[],leadJobs:[],remoteWorkers:[],remoteConfigured:false}
  else if(path==='/api/plugins/catalog'){registryReads.plugins++;body={items:[{name:'demo.extension',displayName:'검색 가능한 플러그인',summary:'카탈로그 검색 및 설치 흐름',featured:true,featuredRank:1}],categories:[],nextCursor:null}}
  else if(path==='/api/plugins/host/plugins')body={plugins:hostPlugins}
  else if(path==='/api/plugins/host/action'&&method==='POST'){
   const {method:action,params}=req.postDataJSON()
   assert.equal(action,'plugins.uninstall')
   assert.equal(params.pluginId,'fixture.plugin')
   hostPlugins=[];body={ok:true}
  }
  else if(path==='/api/plugins/operations')body=[]
  else if(path==='/api/mcp'){
   if(method==='POST'){
    const data=req.postDataJSON()
    mcpInstalls.push(data)
    const server={name:data.name,description:catalogMcp.description,enabled:data.enabled,command:data.command,args:data.args}
    mcpServers=[...mcpServers,server]
    body=server
   }else body=mcpServers
  }
  else if(path==='/api/mcp/catalog'){registryReads.mcp++;body=[catalogMcp]}
  else if(path==='/api/mcp/discover')body=[{server:catalogMcp.name}]
  else if(path==='/api/extensions/apps')body=[{id:'unrelated-sdk-app',manifest:{name:'SDK 플러그인',version:'1.0.0',description:'SDK 확장'},enabled:true}]
  else if(path==='/api/skills')body=savedSkills
  else if(path.startsWith('/api/skills/')&&method==='DELETE'){
   const id=decodeURIComponent(path.slice('/api/skills/'.length))
   savedSkills=savedSkills.filter(skill=>skill.id!==id)
   body={removed:true,id}
  }
  else if(path==='/api/skill-catalog'){registryReads.skills++;body={items:[catalogSkill]}}
  else if(path==='/api/skill-catalog/import'&&method==='POST'){
   const payload=req.postDataJSON()
   assert.equal(payload.id,catalogSkill.id)
   savedSkills=[...savedSkills,{id:catalogSkill.id,name:catalogSkill.name,instructions:catalogSkill.description,enabled:false,source:catalogSkill.source}]
   body=savedSkills.at(-1)
  }
  else if(path==='/api/capabilities')body={items:[]}
  else if(path==='/api/channels/catalog')body=[]
  else if(path==='/api/channels')body=[]
  else if(path.startsWith('/api/extensions')){
   const data=method==='POST'?req.postDataJSON():null
   calls.push({path,method,data,q:url.searchParams.get('q')})
   if(path==='/api/extensions/registries'){
    if(method==='POST')registries=data
    body=registries
   }else if(path==='/api/extensions/catalog')body={items:[entry],errors:[]}
   else if(path==='/api/extensions'){
    if(method==='POST'){
     assert.equal(data.confirmed,true);assert.equal(data.source,source)
     const item=data.manifest.version==='2.0.0'?updated:entry
     body={id:item.manifest.id,manifest:item.manifest,source,revision:item.revision,enabled:false}
     installed=[body]
    }else body=installed
   }else if(path==='/api/extensions/fixture/enable'){
    assert.equal(data.confirmed,data.enabled)
    if(data.enabled)assert.equal(data.expectedRevision,installed[0].revision)
    installed=[{...installed[0],enabled:data.enabled}];body=installed[0]
   }else if(path==='/api/extensions/fixture/status')body={id:'fixture',enabled:installed[0].enabled,compatible:true,integrityOk:true,runtimeOk:true}
   else if(path==='/api/extensions/fixture/versions')body={installedRevision:installed[0].revision,items:[updated],reason:'checked'}
   else if(path==='/api/extensions/fixture'&&method==='DELETE'){installed=[];body={removed:true}}
  }
  await route.fulfill({status:200,contentType:'application/json',body:JSON.stringify(body)})
 })
 await page.goto(origin+'/#/connections',{waitUntil:'domcontentloaded'})
 await page.getByRole('button',{name:'확장 프로그램',exact:true}).click({timeout:15000})
 const store=page.locator('[data-extension-store]')
 await store.waitFor()
 const search=store.getByRole('textbox',{name:'확장 프로그램 검색'})
 await search.fill('문서')
 await store.getByRole('button',{name:'검색',exact:true}).click()
 await store.getByRole('button',{name:'설치',exact:true}).click()
 let dialog=page.getByRole('dialog',{name:'문서 도우미'})
 await dialog.getByText('설치 전 확인').waitFor()
 assert.equal(calls.filter(c=>c.path==='/api/extensions'&&c.method==='POST').length,0)
 await dialog.getByRole('button',{name:'확인하고 설치'}).click()
 await dialog.getByRole('button',{name:'활성화',exact:true}).waitFor()
 assert.equal(installed[0].enabled,false)
 await dialog.getByRole('button',{name:'활성화',exact:true}).click()
 await dialog.getByRole('button',{name:'확인하고 활성화'}).click()
 await dialog.getByRole('button',{name:'비활성화',exact:true}).waitFor()
 await dialog.getByRole('button',{name:'상태 확인'}).click()
 await dialog.getByText('파일 무결성 정상').waitFor()
 await dialog.getByRole('button',{name:'버전 확인'}).click()
 await dialog.getByRole('button',{name:'버전 검토'}).click()
 await dialog.getByRole('button',{name:'확인하고 설치'}).click()
 await dialog.getByRole('button',{name:'활성화',exact:true}).waitFor()
 assert.equal(installed[0].manifest.version,'2.0.0')
 assert.equal(installed[0].enabled,false,'updates require fresh activation')
 await dialog.getByRole('button',{name:'닫기',exact:true}).click()
 await store.getByRole('combobox',{name:'활성 상태 필터'}).selectOption('enabled')
 await store.getByText('조건에 맞는 확장이 없습니다',{exact:true}).waitFor()
 await store.getByRole('combobox',{name:'활성 상태 필터'}).selectOption('all')
 await page.setViewportSize({width:390,height:844})
 await store.getByRole('button',{name:'관리',exact:true}).click()
 dialog=page.getByRole('dialog',{name:'문서 도우미'})
 await dialog.getByRole('button',{name:'삭제',exact:true}).click()
 await dialog.getByRole('button',{name:'데이터 포함 삭제'}).click()
 await store.getByText('설치된 확장이 없습니다',{exact:true}).waitFor()
 assert.equal(installed.length,0)
 // Navigation between MCP discovery and installed-only must not reuse the
 // previous React useState initializer. Verify real browser semantics.
 await page.getByRole('button',{name:'MCP 마켓',exact:true}).click()
 const market=page.getByRole('region',{name:'플러그인 둘러보기'})
 const installedToggle=market.getByRole('checkbox',{name:'설치된 항목만'})
 await installedToggle.waitFor()
 assert.equal(await installedToggle.isChecked(),false,'discovery must show unfiltered catalog')
 await market.getByText('검색 가능한 플러그인',{exact:true}).waitFor()
 const gridDisplay=await market.locator('.plugin-catalog-grid').first().evaluate(element=>getComputedStyle(element).display)
 assert.equal(gridDisplay,'grid','embedded plugin cards must keep their marketplace layout')
 // Destructive uninstall must be inert when declined, then remove exactly the chosen plugin.
 const hostCard=market.locator('.plugin-catalog-card').filter({hasText:'설치된 테스트 플러그인'})
 await hostCard.getByRole('button',{name:'상세 보기: 설치된 테스트 플러그인'}).click()
 const removeHost=market.getByRole('button',{name:'제거',exact:true})
 page.once('dialog',dialog=>{assert.match(dialog.message(),/설치된 테스트 플러그인/);void dialog.dismiss()})
 await removeHost.click()
 assert.equal(hostPlugins.length,1,'cancelled uninstall must not call host action')
 page.once('dialog',dialog=>void dialog.accept())
 await removeHost.click()
 await market.getByRole('button',{name:'플러그인',exact:true}).waitFor()
 assert.equal(hostPlugins.length,0,'confirmed uninstall must remove selected plugin')
 await market.getByRole('button',{name:'플러그인',exact:true}).click()
 // A local MCP package may execute code. The user must see its command before POST/discovery.
 await market.getByRole('region',{name:'기타 연결'}).getByText('새 MCP 서버',{exact:true}).waitFor()
 const mcpCard=market.locator('.plugin-catalog-card').filter({hasText:'새 MCP 서버'})
 await mcpCard.getByRole('button',{name:'설치',exact:true}).waitFor()
 page.once('dialog',dialog=>{assert.match(dialog.message(),/npx -y example-mcp@1\.2\.3/);void dialog.dismiss()})
 await mcpCard.getByRole('button',{name:'설치',exact:true}).click()
 assert.equal(mcpInstalls.length,0,'cancelled MCP install must not POST server credentials or spawn')
 page.once('dialog',dialog=>void dialog.accept())
 await mcpCard.getByRole('button',{name:'설치',exact:true}).click()
 await market.getByRole('button',{name:'플러그인',exact:true}).waitFor()
 assert.equal(mcpInstalls.length,1,'accepted MCP install must create only one server')
 assert.equal(mcpInstalls[0].command,'npx')
 assert.deepEqual(mcpInstalls[0].args,['-y','example-mcp@1.2.3'])
 await market.getByRole('button',{name:'플러그인',exact:true}).click()
 await market.getByRole('button',{name:'추천',exact:true}).click()
 await market.getByText('검색 가능한 플러그인',{exact:true}).waitFor()
 assert.equal(await market.getByText('연결된 MCP 서버',{exact:true}).count(),0,'recommended filter must exclude unrelated MCP installations')
 await market.getByRole('button',{name:'전체',exact:true}).click()
 await market.getByText('연결된 MCP 서버',{exact:true}).waitFor()
 const readsBeforeInstalled={...registryReads}
 await page.getByRole('button',{name:'MCP 서버',exact:true}).click()
 await market.getByRole('checkbox',{name:'설치된 항목만'}).waitFor()
 assert.equal(registryReads.plugins,readsBeforeInstalled.plugins,'installed MCP must not call remote plugin catalog')
 assert.equal(registryReads.mcp,readsBeforeInstalled.mcp,'installed MCP must not call remote MCP registry')
 assert.equal(await market.getByRole('checkbox',{name:'설치된 항목만'}).isChecked(),true)
 await market.getByText('연결된 MCP 서버',{exact:true}).waitFor()
 assert.equal(await market.getByText('SDK 플러그인',{exact:true}).count(),0,'the MCP servers view must not leak installed SDK apps')
 assert.equal(await market.getByText('검색 가능한 플러그인',{exact:true}).count(),0)
 await page.getByRole('button',{name:'MCP 마켓',exact:true}).click()
 await market.getByRole('checkbox',{name:'설치된 항목만'}).waitFor()
 assert.equal(await market.getByRole('checkbox',{name:'설치된 항목만'}).isChecked(),false,'switching back must reset installed-only filter')
 await market.getByText('검색 가능한 플러그인',{exact:true}).waitFor()
 // Skills and the skill marketplace are distinct operations, not two
 // buttons rendering the same mixed skill list.
 const skillReadsBefore=registryReads.skills
 await page.getByRole('button',{name:'스킬',exact:true}).click()
 const ownedSurface=page.locator('[data-skill-surface="installed"]')
 await ownedSurface.getByText('설치된 작업 스킬',{exact:true}).waitFor()
 assert.equal(registryReads.skills,skillReadsBefore,'installed skill list must not fetch the marketplace')
 assert.equal(new URL(page.url()).hash,'#/connections?section=skills')
 assert.equal(await ownedSurface.getByText('새로운 마켓 스킬',{exact:true}).count(),0)
 await page.getByRole('button',{name:'스킬 마켓',exact:true}).click()
 const catalogSurface=page.locator('[data-skill-surface="catalog"]')
 await catalogSurface.getByText('새로운 마켓 스킬',{exact:true}).waitFor()
 assert.ok(registryReads.skills>skillReadsBefore,'marketplace must fetch when opened')
 assert.equal(new URL(page.url()).hash,'#/connections?section=skill-market')
 assert.equal(await catalogSurface.getByText('설치된 작업 스킬',{exact:true}).count(),0)
 await catalogSurface.getByRole('button',{name:'추가',exact:true}).click()
 await catalogSurface.getByText('추가할 수 있는 스킬이 없습니다.').waitFor()
 await page.getByRole('button',{name:'스킬',exact:true}).click()
 await ownedSurface.getByText('새로운 마켓 스킬',{exact:true}).waitFor()
 await page.reload({waitUntil:'domcontentloaded'})
 await page.locator('[data-skill-surface="installed"]').getByText('새로운 마켓 스킬',{exact:true}).waitFor()
 assert.equal(new URL(page.url()).hash,'#/connections?section=skills')
 const removeImported=page.locator('[data-skill-surface="installed"]').getByRole('button',{name:'제거',exact:true}).last()
 page.once('dialog',dialog=>void dialog.dismiss())
 await removeImported.click()
 assert.equal(savedSkills.some(skill=>skill.id===catalogSkill.id),true,'cancelled removal must preserve the saved skill')
 page.once('dialog',dialog=>void dialog.accept())
 await removeImported.click()
 await page.locator('[data-skill-surface="installed"]').getByText('새로운 마켓 스킬',{exact:true}).waitFor({state:'detached'})
 assert.equal(savedSkills.some(skill=>skill.id===catalogSkill.id),false,'confirmed removal must delete only the selected skill')
 assert.ok(calls.some(c=>c.path==='/api/extensions/catalog'&&c.q==='문서'))
 assert.ok(calls.some(c=>c.path==='/api/extensions/fixture/versions'))
 assert.deepEqual(errors,[])
 console.log('PASS: SDK extension lifecycle, MCP consent, plugin uninstall consent, navigation and skill removal')
}finally{await browser?.close();server.kill('SIGTERM')}
