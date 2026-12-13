// One surface per job: MCP/plugins/skills/accounts/tools are tabs of 설정 > 연결,
// and none of the duplicated-looking labels hides which one owns what.
import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {modelCardLabel, providerNamesModel, readableModel} from '../src/utils/modelLabel.ts'

const source=path=>readFileSync(fileURLToPath(new URL('../'+path,import.meta.url)),'utf8')
const connections=source('src/pages/Connections.tsx')
const app=source('src/App.tsx')
const chat=source('src/pages/Chat.tsx')
const agents=source('src/pages/Agents.tsx')
const shell=source('src/components/WorkspaceShell.tsx')
const inventory=source('src/pages/extensions/InstalledInventory.tsx')

test('every connection tab states its own job in one line',()=>{
 const ids=[...connections.matchAll(/\{id:'(channels|quick-connect|market|ai-trends|installed|skills|plugins|capabilities)'/g)].map(match=>match[1])
 assert.deepEqual(ids,['channels','quick-connect','market','ai-trends','installed','skills','plugins','capabilities'])
 for(const id of ids){
  const key=id.includes('-')?`'${id}'`:id
  assert.match(connections,new RegExp(key.replace(/'/g,"'")+':\\{ko:'),`missing hint for ${id}`)
 }
 assert.match(connections,/className="connection-tab-hint"/)
 assert.match(connections,/title=\{english\?tabHints\[id\]\?\.en:tabHints\[id\]\?\.ko\}/)
 // The inst알led tab and the marketplace must not both claim installation.
 const installed=connections.match(/installed:\{ko:'([^']+)'/)?.[1]||''
 assert.match(installed,/설치/)
 assert.match(installed,/마켓/)
})

test('legacy extension and capabilities hashes open the matching tab instead of a second page',()=>{
 assert.match(app,/extensions:\{page:'connections',section:'market'\}/)
 assert.match(app,/capabilities:\{page:'connections',section:'capabilities'\}/)
 assert.doesNotMatch(app,/lazy\(\(\)=>import\('\.\/pages\/Extensions'\)/)
 assert.doesNotMatch(app,/lazy\(\(\)=>import\('\.\/pages\/Capabilities'\)/)
 assert.match(app,/page==='connections'&&<ConnectionsPage initialSection=\{section\}\/>/)
 assert.equal((app.match(/<ConnectionsPage/g)||[]).length,1)
 assert.match(connections,/const \[section,setSection\]=useState<Section>\(\(\)=>initialSection\(requestedSection\)\)/)
})

test('chat commands land on the tab that owns the thing they name',()=>{
 assert.match(chat,/#\/connections\?section=market/)
 assert.match(chat,/name==='skills'\?'#\/connections\?section=skills'/)
 assert.doesNotMatch(chat,/#\/extensions/)
})

test('agent cards print the model once, with the device slug instead of its hex route',()=>{
 const route='device/20f557d1d124784ee98a4fdaf2dcbcad0d/qwen4-35b-a3b-ud-iq2.xx'
 const shown=modelCardLabel('DOMINION Cloud · '+route,route)
 assert.equal(shown.provider,'DOMINION Cloud')
 assert.equal(shown.model,'qwen4-35b-a3b-ud-iq2.xx')
 assert.equal(providerNamesModel('DOMINION Cloud · '+route,route),true)
 assert.equal(readableModel(route),'qwen4-35b-a3b-ud-iq2.xx')
 assert.equal(readableModel('openai/gpt-5'),'openai/gpt-5')
 assert.equal(readableModel(route,'Qwen4 35B'),'Qwen4 35B')
 const plain=modelCardLabel('OpenRouter 무료 · GPT-5','openai/gpt-5')
 assert.equal(plain.provider,'OpenRouter 무료 · GPT-5')
 assert.equal(plain.model,'openai/gpt-5')
 const unset=modelCardLabel('대화에서 선택','')
 assert.deepEqual(unset,{provider:'대화에서 선택',model:''})
 assert.match(agents,/modelCardLabel\(providerName, modelId\)/)
 assert.doesNotMatch(agents,/\{a\.providerId&&<span>\{a\.model \|\|/)
})

test('the "pick a model later" banner appears only while an agent has no model',()=>{
 assert.match(agents,/const agentsMissingModel = agents\.value\.some\(/)
 assert.match(agents,/\{agentsMissingModel && \(/)
 const banner=agents.slice(agents.indexOf('{agentsMissingModel && ('),agents.indexOf('{bulkNotice &&'))
 assert.match(banner,/agents\.modelLater/)
})

test('the collapsed settings rail shows a status dot, never a stacked label',()=>{
 assert.match(shell,/const rail=settingsOnly&&!navOpen/)
 assert.match(shell,/\{rail\s*\? <span className="sr-only">\{status\}<\/span>/)
 assert.match(shell,/truncate whitespace-nowrap text-ui-tiny text-muted-strong/)
 assert.doesNotMatch(shell,/size-2 rounded-full/)
})

test('the installed tab lists every installed item with turn-off and remove in place',()=>{
 assert.match(connections,/\{section==='installed'&&!embedded&&<InstalledInventory\/>\}/)
 assert.match(inventory,/useRemote<Skill\[]>\('\/api\/skills',\[\]\)/)
 assert.match(inventory,/useRemote<McpServer\[\]>\('\/api\/mcp',\[\]\)/)
 assert.match(inventory,/useRemote<\{plugins:HostPlugin\[\]\}>\('\/api\/plugins\/host\/plugins'/)
 assert.match(inventory,/useRemote<SdkApp\[\]>\('\/api\/extensions\/apps',\[\]\)/)
 // Turn off = the same connection switch each detail screen uses.
 assert.match(inventory,/post\('\/api\/skills',\{\.\.\.skill,enabled:!skill\.enabled/)
 assert.match(inventory,/post\('\/api\/mcp',\{\.\.\.server,enabled:!server\.enabled\}\)/)
 assert.match(inventory,/plugins\.setEnabled/)
 assert.match(inventory,/\/state',\{enabled:!app\.enabled\}/)
 // Remove = the real delete route, never a hidden UI-only flag.
 assert.match(inventory,/del\('\/api\/skills\/'\+encodeURIComponent\(skill\.id\)\)/)
 assert.match(inventory,/del\('\/api\/mcp\/'\+encodeURIComponent\(server\.id\)\)/)
 assert.match(inventory,/plugins\.uninstall/)
 assert.match(inventory,/del\(endpoint|del\('\/api\/extensions\/apps\/'/)
 assert.match(inventory,/window\.confirm/)
 assert.match(inventory,/dominion-data-change/)
})
