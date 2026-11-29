import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {resolve,dirname} from 'node:path'
import {
 channelsByKind,visibleChannelCatalog,channelDraftMissing,channelStatusTone,
} from '../src/utils/connectionState.ts'
import {canonicalWorkspaceHash,workspaceView} from '../src/utils/workspaceRouting.ts'

const dir=dirname(fileURLToPath(import.meta.url))
const page=readFileSync(resolve(dir,'../src/pages/Connections.tsx'),'utf8')
const extensions=readFileSync(resolve(dir,'../src/pages/Extensions.tsx'),'utf8')
const pluginCatalog=readFileSync(resolve(dir,'../src/pages/extensions/PluginCatalog.tsx'),'utf8')
const pluginInstallAdapters=readFileSync(resolve(dir,'../src/pages/extensions/catalog/installAdapters.ts'),'utf8')
const pluginSurfaces=readFileSync(resolve(dir,'../src/pages/extensions/catalog/PluginSurfaces.tsx'),'utf8')
const mcpSettings=readFileSync(resolve(dir,'../src/pages/extensions/McpPluginSettings.tsx'),'utf8')
const mcpCollection=readFileSync(resolve(dir,'../../src/api/collections.rs'),'utf8')
const nav=readFileSync(resolve(dir,'../src/components/WorkspaceNavigation.tsx'),'utf8')
const ui=readFileSync(resolve(dir,'../src/components/ui/WorkspaceUI.tsx'),'utf8')
const capabilities=readFileSync(resolve(dir,'../src/pages/Capabilities.tsx'),'utf8')
const accounts=readFileSync(resolve(dir,'../src/components/ConnectedAccounts.tsx'),'utf8')
const modelHub=readFileSync(resolve(dir,'../src/features/models/useModelHub.ts'),'utf8')
const modelDialog=readFileSync(resolve(dir,'../src/features/models/ConnectionTools.tsx'),'utf8')
const models=readFileSync(resolve(dir,'../src/pages/Models.tsx'),'utf8')
const settings=readFileSync(resolve(dir,'../src/pages/SettingsHub.tsx'),'utf8')
const memory=readFileSync(resolve(dir,'../src/pages/Memory.tsx'),'utf8')
const prompts=readFileSync(resolve(dir,'../src/pages/Prompts.tsx'),'utf8')
const workspace=readFileSync(resolve(dir,'../src/workspacePages.tsx'),'utf8')
const routingHook=readFileSync(resolve(dir,'../src/hooks/useWorkspaceNavigation.ts'),'utf8')
const ko=readFileSync(resolve(dir,'../src/i18n/ko.ts'),'utf8')
const en=readFileSync(resolve(dir,'../src/i18n/en.ts'),'utf8')
const entry=(id,name=id,fields=[])=>({
 id,name,category:'community',mode:'webhook',description:'Channel',docs:'',available:true,
 status:'available',features:[],fields,requiresRoom:true,
})
const binding=(kind,id)=>({
 kind,id,name:id,agentId:'',providerId:'',model:'',enabled:true,
 mentionOnly:true,status:'connected',configured:true,credentialsPresent:{token:true},
})

test('MCP registry and MCP server UI does not mislabel MCPs as generic tools',()=>{
 assert.match(ko,/'ext\.registry': '공식 MCP 레지스트리'/)
 assert.match(ko,/'ext\.connectedServers': '등록된 MCP 서버'/)
 assert.match(ko,/'ext\.tab\.servers': 'MCP 서버'/)
 assert.match(ko,/'ext\.toolSearch': 'MCP 연결 확인'/)
 assert.match(ko,/'ext\.url': 'MCP 서버 주소'/)
 assert.match(ko,/'ext\.realTools': 'MCP에서 제공하는 기능'/)
 assert.match(en,/'ext\.registry': 'Official MCP Registry'/)
 assert.match(extensions,/PluginCatalog/)
 assert.match(pluginCatalog,/MCP Registry/)
 assert.match(extensions,/kind=\{mcpOnly\?'mcp':undefined\}/)
 assert.doesNotMatch(pluginCatalog,/추천 도구 보기|주요 도구 연결|<Blocks size=\{17\} \/> 도구/)
})

test('Service connections reuses the real MCP registry and installed editor, without a new navigation item',()=>{
 assert.match(page,/id:'mcp' as const,label:tr\('MCP 연결','MCP connections'\)/)
 assert.match(page,/id:'registry' as const,label:tr\('MCP 레지스트리','MCP registry'\)/)
 assert.match(page,/import\('\.\/Extensions'\)/)
 assert.match(page,/section=\{view==='mcp'\?'installed':view==='registry'\?'market':view\}/)
 assert.match(page,/onMcpRegistered=\{\(\)=>choose\('mcp'\)\}/)
 assert.match(extensions,/onMcpRegistered=\{onMcpRegistered\}/)
 assert.match(pluginCatalog,/onRegistered:onMcpRegistered/)
 assert.match(pluginInstallAdapters,/c\.onRegistered\?\.\(\)/)
 assert.match(pluginCatalog,/\[filter,setFilter\]=useState\(initialCategory\)/)
 assert.match(pluginCatalog,/usePluginDirectory\(filter,search,installedOnly,kind\)/)
 assert.match(pluginCatalog,/reload:catalog\.reload/)
 assert.match(pluginInstallAdapters,/await c\.reload\(\)/)
 assert.match(mcpSettings,/post<Connection>\('\/api\/mcp'/)
 assert.match(mcpSettings,/get<\{server:string\}\[]>\('\/api\/mcp\/discover'\)/)
 assert.equal((nav.match(/id:'connections' as const/g)||[]).length,1)
 assert.equal((nav.match(/id:'extensions' as const/g)||[]).length,0)
})

test('one sidebar entry per destination, with MCP plugins and skills in Service Connections',()=>{
 assert.match(nav,/id:'connections' as const,label:tr\('서비스 연결','Connected services'\)/)
 assert.match(nav,/id:'memory' as const,label:tr\('기억','Memory'\)/)
 assert.match(nav,/tools\.map\(renderItem\)/)
 assert.doesNotMatch(nav,/id:'models' as const|id:'prompts' as const|id:'capabilities' as const|id:'extensions' as const/)
 assert.doesNotMatch(nav,/전체 기능|All features|extra\.map\(renderItem\)/)
 assert.match(page,/id:'plugins',label:tr\('확장 프로그램','Extensions'\)/)
 assert.match(page,/id:'skills',label:tr\('스킬','Skills'\)/)
 assert.match(page,/section=\{view==='mcp'\?'installed':view==='registry'\?'market':view\}/)
 assert.match(page,/<ViewTabs value=\{view\}/)
 assert.match(ui,/export function ViewTabs/)
 assert.match(extensions,/tab==='plugins'\?<PluginCatalog/)
 assert.match(extensions,/section==='skills'\|\|section==='skill-market'\?'skills'/)
 assert.match(extensions,/<SkillLibrary\/>/)
})

test('memory owns personas and prompts; settings owns AIs and native capabilities',()=>{
 assert.match(memory,/id:'personas',label:tr\('AI·페르소나','AIs & personas'\)/)
 assert.match(memory,/id:'shared',label:tr\('공통·시스템 지침','Shared & system instructions'\)/)
 assert.match(memory,/<PromptsPage section=\{view==='memories'\?'shared':view\} embedded\/>/)
 assert.match(prompts,/<SystemPromptPanel\/>/)
 assert.match(prompts,/<AgentsPage embedded/)
 assert.match(settings,/id:'ai',label:tr\(/)
 assert.match(settings,/id:'features',label:tr\(/)
 assert.match(settings,/\{view==='ai'&&<ModelHub\/>\}/)
 assert.match(settings,/\{view==='features'&&/)
 assert.match(settings,/<CapabilitiesPage embedded navigate=\{\(\)=>navigate\('connections'\)\}\/>/)
 assert.match(settings,/<OperationsPage section="settings" settingsArea="runtime"\/>/)
 assert.match(workspace,/render: \(navigate: Navigate\) => <SettingsHub navigate=\{navigate\} \/>/)
 assert.match(routingHook,/canonicalWorkspaceHash\(window\.location\.hash\)/)
 assert.match(capabilities,/embedded\?\[\]:catalog\.value/)
})

test('old navigation links resolve to the new location without losing prompt targets',()=>{
 const expected=[
  ['#/models','#/settings?view=ai'],
  ['#/capabilities','#/settings?view=features'],
  ['#/extensions','#/connections?view=mcp'],
  ['#/extensions?tab=market','#/connections?view=registry'],
  ['#/extensions?tab=plugins','#/connections?view=plugins'],
  ['#/extensions?tab=skills','#/connections?view=skills'],
  ['#/home','#/settings?view=overview'],
  ['#/activity','#/settings?view=activity'],
  ['#/prompts','#/memory?view=shared'],
  ['#/prompts?view=groups&room=g1','#/memory?view=groups&room=g1'],
  ['#/agents?agent=a1','#/memory?agent=a1&view=personas'],
 ]
 for(const [before,after] of expected)assert.equal(canonicalWorkspaceHash(before),after,before)
 assert.equal(canonicalWorkspaceHash('#/chat?session=s1'),'#/chat?session=s1')
 assert.equal(canonicalWorkspaceHash('#/connections?view=mcp'),'#/connections?view=mcp')
 assert.equal(canonicalWorkspaceHash('#/memory?view=personas'),'#/memory?view=personas')
})

test('filters deduplicate catalog and prioritize saved connections',()=>{
 const bound=channelsByKind([binding('telegram','b1')])
 const list=[entry('discord','Discord'),entry('telegram','Telegram'),entry('telegram','Telegram Duplicate')]
 assert.deepEqual(visibleChannelCatalog(list,bound,'','all',false).map(x=>x.id),['telegram','discord'])
 assert.deepEqual(visibleChannelCatalog(list,bound,'','all',true).map(x=>x.id),['telegram'])
 assert.deepEqual(visibleChannelCatalog(list,bound,'b1','all',false).map(x=>x.id),['telegram'])
 assert.deepEqual(visibleChannelCatalog(list,bound,'discord','workplace',false).map(x=>x.id),[])
})

test('channel draft keeps stored secret but rejects blank required credentials',()=>{
 const item=entry('telegram','Telegram',[
  {key:'token',label:'Token',type:'secret',required:true},
  {key:'chatId',label:'Chat',type:'text',required:true},
 ])
 assert.deepEqual(channelDraftMissing(item,{name:'Account',enabled:true,chatId:'room',roomId:'r1',credentialsPresent:{token:true}}),[])
 assert.deepEqual(channelDraftMissing(item,{name:'Account',enabled:true,chatId:'',roomId:'r1'}),['token','chatId'])
 assert.deepEqual(channelDraftMissing(item,{name:'Account',enabled:true,chatId:'target',token:'123'}),['roomId'])
 assert.deepEqual(channelDraftMissing(item,{name:'Account',enabled:false,chatId:'target',token:'123'}),[])
 assert.deepEqual(channelDraftMissing(item,{name:'  ',enabled:false,chatId:'target',token:'123'}),['name'])
})

test('health indicators never call disabled or broken channels connected',()=>{
 const base=binding('discord','d1')
 assert.equal(channelStatusTone(base),'online')
 assert.equal(channelStatusTone({...base,enabled:false}),'disabled')
 assert.equal(channelStatusTone({...base,status:'error'}),'error')
 assert.equal(channelStatusTone({...base,runtimeError:'auth rejected'}),'error')
 assert.equal(channelStatusTone({...base,configured:false}),'error')
 assert.equal(channelStatusTone({...base,status:'starting'}),'pending')
})

test('MCP and native capabilities are represented in the unified plugin catalog',()=>{
 assert.doesNotMatch(pluginCatalog,/pluginRemote|setPluginRemote/)
 assert.match(pluginCatalog,/usePluginDirectory\(/)
 assert.match(pluginCatalog,/\[filter,setFilter\]=useState\(initialCategory\)/)
 assert.match(pluginCatalog,/installPlugin\(plugin,/)
 assert.match(pluginInstallAdapters,/accepts:plugin=>Boolean\(plugin\.connection\)/)
 assert.match(pluginSurfaces,/item\.nativeTools/)
 assert.match(capabilities,/embedded\?\[\]:catalog\.value/)
 assert.match(extensions,/if\(embedded\)return content/)
})

test('opening GitHub device URL does not submit CLI confirmation prematurely',()=>{
 const link=accounts.match(/<a href=\{githubCli.url[\s\S]*?<\/a>/)?.[0]
 assert.ok(link)
 assert.doesNotMatch(link,/\/api\/providers\/cli\/github\/login\/input/)
 assert.match(accounts,/navigator\.clipboard\.writeText/)
})

test('each installed MCP plugin is independently switchable from its plugin detail',()=>{
 assert.match(pluginSurfaces,/item\.installed\?<McpPluginSettings/)
 assert.match(mcpSettings,/record\.enabled\?\(en\?'Disable':'비활성화'\)/)
 assert.match(mcpSettings,/post<Connection>\('\/api\/mcp'/)
 assert.match(mcpSettings,/del\('\/api\/mcp\/'\+encodeURIComponent/)
 assert.match(mcpSettings,/disabled=\{busy\|\|!record\.enabled\}/)
})

test('MCP settings use the backend apiKey credential contract and preserve stored extras on edit',()=>{
 assert.match(mcpCollection,/\.get\("apiKey"\)/)
 assert.match(mcpSettings,/post<Connection>\('\/api\/mcp',\{\.\.\.record,/)
 assert.match(mcpSettings,/token\?\{apiKey:token\}/)
 assert.doesNotMatch(mcpSettings,/token\?\{token\}/)
 assert.match(mcpSettings,/record\.transport\|\|\(record\.packageName\?'stdio':'http'\)/)
})

test('local model connections expose the saved tool adapter rather than hiding compat mode',()=>{
 assert.match(modelHub,/toolMode:kind==='codex'\?'compat':toolMode/)
 assert.match(modelHub,/setToolMode\(preset\.local\|\|preset\.kind==='ollama'\?'native':'auto'\)/)
 assert.match(modelDialog,/value=\{toolMode\}/)
 assert.match(modelDialog,/<option value="native">/)
 assert.match(modelDialog,/<option value="compat">/)
 assert.match(models,/provider\.toolMode==='compat'/)
})

test('subpage readers share canonical URLs and keep reply settings separate',()=>{
 assert.equal(workspaceView('#/models','settings'),'ai')
 assert.equal(workspaceView('#/extensions?tab=market','connections'),'registry')
 assert.equal(workspaceView('#/agents?agent=a1','memory'),'personas')
 assert.equal(workspaceView('#/settings?view=reply','settings'),'reply')
 assert.equal(workspaceView('#/settings?view=reply','connections'),null)
 assert.match(settings,/id:'reply'/)
 const workspacePage=readFileSync(resolve(dir,'../src/components/WorkspacePage.tsx'),'utf8')
 assert.match(workspacePage,/replyView&&<section className="workspace-reply-preferences/)
 assert.match(workspacePage,/mode==='rooms'/)
})

test('direct chat cannot advertise automatic learning when execution will ignore it',()=>{
const chat=[readFileSync(resolve(dir,'../src/pages/Chat.tsx'),'utf8'),readFileSync(resolve(dir,'../src/pages/chat/contracts.ts'),'utf8'),readFileSync(resolve(dir,'../src/pages/chat/useChatPageController.ts'),'utf8'),readFileSync(resolve(dir,'../src/pages/chat/ChatPageView.tsx'),'utf8')].join('\n')
 const prefs=readFileSync(resolve(dir,'../src/components/ConversationSettings.tsx'),'utf8')
 assert.ok(chat.includes('autoLearnUnavailable={!agentMode}'))
 assert.ok(prefs.includes('checked={autoLearn} disabled={optionsBusy||autoLearnUnavailable}'))
})
