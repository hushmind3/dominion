import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {resolve,dirname} from 'node:path'

const dir=dirname(fileURLToPath(import.meta.url))
const read=(path)=>readFileSync(resolve(dir,path),'utf8')

// UX contract: tabs sit on one line at the very top of their page,
// no toggle duplicates a tab, status values are never rendered raw in
// English, and cards do not pad empty space just to line up.
test('agents and memory tabs are one line above the headline',()=>{
 for(const file of ['../src/pages/Agents.tsx','../src/pages/Memory.tsx']){
  const page=read(file)
  const tab=page.search(/<nav[^>]*aria-label|role="tablist"/)
  const headline=page.indexOf('<Headline')
  assert.ok(tab>=0&&headline>tab,`${file}: tab line must precede the headline`)
  assert.doesNotMatch(page.slice(tab,headline),/flex-wrap/,`${file}: tab line must not wrap`)
 }
})

test('market has no installed-only toggle duplicating the installed tab',()=>{
 const catalog=read('../src/pages/extensions/PluginCatalog.tsx')
 assert.doesNotMatch(catalog,/setInstalledOnly|설치된 항목만/)
 assert.match(read('../src/pages/Market.tsx'),/initialInstalledOnly/)
})

test('status values are translated, never rendered raw',()=>{
 for(const file of [
  '../src/components/NativeAgentPanel.tsx',
  '../src/components/TeamWorkflowPanel.tsx',
  '../src/components/RemoteWorkPanel.tsx',
  '../src/components/ConnectedAccounts.tsx',
 ]){
  assert.doesNotMatch(read(file),/>\{[^}]*\.status\}</,`${file}: raw status`)
 }
 assert.doesNotMatch(read('../src/pages/Channels.tsx'),/return statusKeys\[status\]\?t\(statusKeys\[status\]\):status/)
 assert.doesNotMatch(read('../src/pages/Rooms.tsx'),/labels\[status\]\?t\(labels\[status\]\):status/)
})

test('market cards do not pad empty space to line up',()=>{
 assert.doesNotMatch(read('../src/pages/extensions/PluginCatalog.tsx'),/min-h-\[132px\]|min-h-\[2\.6em\]/)
 assert.doesNotMatch(read('../src/pages/extensions/StandardMarket.tsx'),/min-h-\[3\.9em\]|>(Skills|Commands|Agents)</)
})

test('korean labels do not leak english chrome',()=>{
 assert.doesNotMatch(read('../src/i18n/ko.ts'),/'conn\.oauthClientSecret': 'Client Secret'/)
 assert.doesNotMatch(read('../src/pages/Rooms.tsx'),/aria-label="Team 작업"/)
})
