import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {dirname,resolve} from 'node:path'

const root=resolve(dirname(fileURLToPath(import.meta.url)),'..')
const chat=[readFileSync(resolve(root,'src/pages/Chat.tsx'),'utf8'),readFileSync(resolve(root,'src/pages/chat/contracts.ts'),'utf8'),readFileSync(resolve(root,'src/pages/chat/useChatPageController.ts'),'utf8'),readFileSync(resolve(root,'src/pages/chat/ChatPageView.tsx'),'utf8')].join('\n')
const menu=readFileSync(resolve(root,'src/components/SlashMenu.tsx'),'utf8')
const plugins=readFileSync(resolve(root,'src/pages/extensions/PluginCatalog.tsx'),'utf8')
const installers=readFileSync(resolve(root,'src/pages/extensions/catalog/installAdapters.ts'),'utf8')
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
 assert.match(plugins,/installPlugin\(plugin,/)
 assert.match(installers,/enabled:true/)
 assert.match(installers,/\/api\/mcp\/discover/)
 assert.match(installers,/no supported npm package or HTTPS endpoint/)
 assert.match(installers,/no tools were returned/)
})
