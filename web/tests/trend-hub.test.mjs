import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {resolve,dirname} from 'node:path'

const dir=dirname(fileURLToPath(import.meta.url))
const read=(path)=>readFileSync(resolve(dir,path),'utf8')
const market=read('../src/pages/Market.tsx')
const catalog=read('../src/pages/extensions/PluginCatalog.tsx')
const skills=read('../src/pages/extensions/SkillLibrary.tsx')
const trends=read('../src/pages/extensions/TrendFeed.tsx')

// Hub-fed market: the catalog arrives quality-sorted from the hubs, so the
// owner gets no manual search box or search state to configure.
test('market has no manual search box or dead search state',()=>{
 assert.doesNotMatch(market,/TextInput|setQuery|query=/)
 assert.doesNotMatch(catalog,/externalQuery|setSearch/)
 assert.doesNotMatch(skills,/needle|query/)
 assert.match(catalog,/usePluginDirectory\(filter,'',installedOnly\)/)
})

test('trend feed shows hub source, stars/likes and accumulated count',()=>{
 assert.match(trends,/GitHub · Hugging Face · dominionai\.kr/)
 assert.match(trends,/sourceLabel\(item\.source\)/)
 assert.match(trends,/item\.stars/)
 assert.match(trends,/item\.likes/)
 assert.match(trends,/누적/)
 // Only GitHub repositories are installable as skills; other hubs link out.
 assert.match(trends,/githubRepo\(item\.url\)&&<Button/)
 assert.doesNotMatch(trends,/filter\(item=>githubRepo/)
})
