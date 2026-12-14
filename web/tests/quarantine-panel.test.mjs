import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {resolve,dirname} from 'node:path'

const dir=dirname(fileURLToPath(import.meta.url))
const read=(path)=>readFileSync(resolve(dir,path),'utf8')
const packs=['uiExtraKo1','uiExtraKo2','uiExtraKo3','uiExtraKo4'].map(n=>{try{return read('../src/i18n/'+n+'.ts')}catch{return ''}}).join('\n')
const panel=read('../src/components/QuarantinePanel.tsx')+'\n'+packs
const operations=read('../src/pages/Operations.tsx')
const router=read('../../src/api/mod.rs')

// Quarantine review queue: the panel is wired to the real list/decide
// endpoints, decisions carry the reviewed hash, and the panel mounts
// on the Operations system tab. Empty queue collapses to one line.
test('quarantine panel reads the queue and decides with the reviewed hash',()=>{
 assert.match(panel,/useRemote<QuarantineItem\[\]>\('\/api\/mcp\/quarantine',\[\]\)/)
 assert.match(panel,/post\('\/api\/mcp\/quarantine\/decide',\{/)
 assert.match(panel,/serverId:item\.serverId,tool:item\.tool,hash:item\.hash,decision/)
 assert.match(panel,/decide\(item,'approve'\)/)
 assert.match(panel,/decide\(item,'reject'\)/)
 // Display shows only the hash prefix; the full hash is for the decide call.
 assert.match(panel,/\{item\.hashPrefix\}/)
 assert.doesNotMatch(panel,/\{item\.hash\}/)
})

test('quarantine routes are registered in the Rust router',()=>{
 assert.match(router,/\.route\("\/api\/mcp\/quarantine", get\(quarantine::list\)\)/)
 assert.match(router,/\.route\("\/api\/mcp\/quarantine\/decide", post\(quarantine::decide_handler\)\)/)
})

test('quarantine panel mounts on the system tab and collapses when empty',()=>{
 assert.match(operations,/QuarantinePanel=lazy\(\(\)=>import\('\.\.\/components\/QuarantinePanel'\)/)
 assert.match(operations,/settingsTab==='system'&&<><Suspense[^>]*><QuarantinePanel\/>/)
 assert.match(panel,/!queue\.loading&&!items\.length/)
 assert.match(panel,/격리된 MCP 도구/)
 assert.match(panel,/검토 대기/)
 // Status values are shown as Korean labels, never raw.
 assert.doesNotMatch(panel,/>\{item\.status\}</)
})
