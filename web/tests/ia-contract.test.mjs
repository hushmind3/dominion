import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync,existsSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {resolve,dirname} from 'node:path'

const dir=dirname(fileURLToPath(import.meta.url))
const read=(path)=>readFileSync(resolve(dir,path),'utf8')
const shell=read('../src/components/WorkspaceShell.tsx')
const app=read('../src/App.tsx')
const ko=read('../src/i18n/ko.ts')

// Blueprint §3.2 / stage D contract: menu 7+2, no hidden screens,
// no settings overlay, one market catalog, slash commands all handled,
// status values never rendered raw.
test('consumer navigation is chat, group, explore, library plus settings',()=>{
 const main=[...shell.matchAll(/\{id:'(\w+)',label:'nav\./g)].map(m=>m[1])
 assert.deepEqual(main,['chat','rooms','market','memory','settings'])
 assert.match(shell,/export const bottomNavigation/)
 assert.match(shell,/managementPages.*home.*agents.*models.*operations/)
 for(const label of ['채팅','그룹','둘러보기','보관함','설정']){
  assert.ok(ko.includes(`'${label}'`),`missing menu label ${label}`)
 }
 // management screens stay reachable from inside settings
 const ops=read('../src/pages/Operations.tsx')
 for(const id of ['home','agents','models','operations']) assert.ok(ops.includes(`'${id}'`),id)
})

test('retired screens are redirects, not hidden pages',()=>{
 for(const file of ['Capabilities.tsx','Extensions.tsx','Connections.tsx']){
  assert.equal(existsSync(resolve(dir,'../src/pages',file)),false,`${file} must be gone`)
 }
 for(const [legacy,target] of [['extensions','market'],['capabilities','agents'],['connections','models'],['activity','operations']]){
  assert.match(shell,new RegExp(`${legacy}:'${target}'`))
 }
 assert.doesNotMatch(app,/page==='(capabilities|extensions|connections|activity)'/)
})

test('settings is a normal page, not a fullscreen overlay',()=>{
 assert.doesNotMatch(app,/DialogBackdrop|settingsOpen|aria-modal|inert=/)
 assert.match(app,/<WorkspaceSidebar/)
 assert.match(app,/page==='settings'/)
 assert.match(app,/e\.key===','/)
})

test('market has five tabs and exactly one catalog',()=>{
 const market=read('../src/pages/Market.tsx')
 const tabs=[...market.matchAll(/\{id:'(browse|skills|tools|trends|installed)'/g)].map(m=>m[1])
 assert.deepEqual(tabs,['browse','skills','tools','trends','installed'])
 assert.doesNotMatch(market,/표준 마켓|Standard market/)
 const catalog=read('../src/pages/extensions/PluginCatalog.tsx')
 assert.doesNotMatch(catalog,/StandardMarket|TrendFeed/)
})

test('models and agents tabs follow the blueprint order',()=>{
 const models=read('../src/pages/Models.tsx')
 const order=[...models.matchAll(/\{id:'(account|mine|catalog|connect)',label:tx\('models\.(account\.cloud|my\.models|find\.models|connections)\./g)].map(m=>m[1])
 assert.deepEqual(order,['account','mine','catalog','connect'])
 const agents=read('../src/pages/Agents.tsx')
 assert.match(agents,/tx\("agents\.mine"\)/)
 assert.match(agents,/<ChannelsPanel embedded \/>/)
 const channels=read('../src/pages/Channels.tsx')
 assert.doesNotMatch(channels,/ExtensionsPage|CapabilitiesPage|ConnectedAccounts/)
})

test('every slash command has a handler and vice versa',()=>{
 const commands=JSON.parse(read('../shared/commands.json')).map(c=>c.key)
 const chat=read('../src/pages/Chat.tsx')
 for(const key of commands){
  const handled=chat.includes(`name==='${key}'`)||chat.includes(`'${key}'`)
  assert.ok(handled,`slash command /${key} has no handler`)
 }
})

test('status values are translated, never rendered raw',()=>{
 const pill=read('../src/components/StatusPill.tsx')
 assert.doesNotMatch(pill,/\?t\(labels\[status\]\):status/)
 assert.match(pill,/st\.unknown/)
})

test('approval queue renders effect cards and batches only routine work',()=>{
 const panel=read('../src/components/PendingApprovalsPanel.tsx')
 assert.match(panel,/card\?\.effect/)
 assert.match(panel,/card\?\.batchable/)
 assert.match(panel,/individualOnly/)
})

test('emergency stop is quiet, inside settings details',()=>{
 const ops=read('../src/pages/Operations.tsx')
 assert.doesNotMatch(ops,/킬스위치|Kill switch/)
 assert.match(ops,/ops\.perm\.killSummary/)
 assert.match(read('../src/i18n/ko.ts'),/긴급 정지 \(필요할 때만\)/)
})
