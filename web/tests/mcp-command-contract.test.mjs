import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {dirname,resolve} from 'node:path'

const root=resolve(dirname(fileURLToPath(import.meta.url)),'..')
const packs=['uiExtraKo1','uiExtraKo2','uiExtraKo3','uiExtraKo4','uiExtraEn1','uiExtraEn2','uiExtraEn3','uiExtraEn4'].map(n=>{try{return readFileSync(resolve(root,'src/i18n/'+n+'.ts'),'utf8')}catch{return ''}}).join('\n')
const chat=readFileSync(resolve(root,'src/pages/Chat.tsx'),'utf8')
const menu=readFileSync(resolve(root,'src/components/SlashMenu.tsx'),'utf8')
const plugins=readFileSync(resolve(root,'src/pages/extensions/PluginCatalog.tsx'),'utf8')+'\n'+packs
const commands=JSON.parse(readFileSync(resolve(root,'shared/commands.json'),'utf8'))

test('/mcp opens the catalog and exposes search/list commands',()=>{
 assert.ok(commands.some(item=>item.key==='mcp'&&item.command==='/mcp'))
 assert.match(menu,/MCP catalog|MCP 검색/)
 assert.match(chat,/if\(name==='mcp'\)/)
 assert.match(chat,/\/api\/(?:plugins\/catalog\?view=search|mcp\/catalog\?q=)/)
 assert.match(chat,/\/api\/mcp/)
 assert.match(chat,/\/mcp search 검색어 · \/mcp list/)
})

test('installing a registry MCP server enables it and verifies its tools',()=>{
 assert.match(plugins,/enabled:true/)
 assert.match(plugins,/\/api\/mcp\/discover/)
 assert.match(plugins,/cannot be connected here yet/)
 assert.match(plugins,/no tools were returned/)
})
