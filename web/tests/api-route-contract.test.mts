// TypeScript frontend -> native Pi Web and Pi product adapter contract.
// This suite does not claim all legacy product routes are already implemented.
import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync,readdirSync,existsSync} from 'node:fs'
import {join,relative} from 'node:path'
import {fileURLToPath} from 'node:url'
import ts from 'typescript'

const root=fileURLToPath(new URL('../../',import.meta.url))
const load=(path:string)=>readFileSync(join(root,path),'utf8')
function files(dir:string):string[]{
 if(!existsSync(dir))return []
 return readdirSync(dir,{withFileTypes:true}).flatMap(entry=>{
  const path=join(dir,entry.name)
  return entry.isDirectory()?files(path):/\.tsx?$/.test(entry.name)?[path]:[]
 })
}

test('every frontend TypeScript module parses with the correct TS/TSX grammar',t=>{
 const sources=files(join(root,'web/src'))
 assert.ok(sources.length>=90,'DOMINION frontend source tree is missing')
 for(const path of sources){
  const source=ts.createSourceFile(path,readFileSync(path,'utf8'),ts.ScriptTarget.Latest,true,path.endsWith('.tsx')?ts.ScriptKind.TSX:ts.ScriptKind.TS)
  const problems=source.parseDiagnostics
  assert.equal(problems.length,0,relative(root,path)+' '+problems.map(p=>ts.flattenDiagnosticMessageText(p.messageText,' ')).join('; '))
 }
 t.diagnostic('Parsed '+sources.length+' frontend TypeScript source modules')
})

test('the original DOMINION frontend has Pi-native and product API wiring',()=>{
 const api=load('web/src/api.ts'),bridge=load('web/src/pi-web.ts')
 const product=load('src/product/http.mjs'),vite=load('web/vite.config.ts')
 assert.match(api,/return piWebFetch\(url,init\)/)
 assert.match(api,/return piWebStream\(data,onEvent,signal\)/)
 assert.match(bridge,/export const piWebEnabled=true as const/)
 for(const path of ['/api/sessions','/api/providers','/api/agents','/api/approvals'])
  assert.ok(bridge.includes(path),'Missing Pi bridge route '+path)
 for(const path of ['/product-api/rooms','/product-api/jobs','/product-api/memories'])
  assert.ok(product.includes(path),'Missing product adapter route '+path)
 assert.match(vite,/['"]\/pi-api['"]\s*:\s*piProxy/)
 assert.match(vite,/productMiddleware/)
 assert.doesNotMatch(vite,/DOMINION_API_URL|cargo run/)
 assert.doesNotMatch(api,/\/api\/chat/)
})

test('unported frontend requests are reported explicitly, not silently simulated',t=>{
 const bridge=load('web/src/pi-web.ts')
 assert.match(bridge,/Pi 원본에 대응하는 기능이 아직 연결되지 않았습니다/)
 assert.match(bridge,/\},501\)/)
 const source=files(join(root,'web/src'))
 const routes=new Set<string>()
 for(const path of source){
  const text=readFileSync(path,'utf8')
  const tree=ts.createSourceFile(path,text,ts.ScriptTarget.Latest,true,path.endsWith('.tsx')?ts.ScriptKind.TSX:ts.ScriptKind.TS)
  const visit=(n:ts.Node):void=>{
   if(ts.isStringLiteralLike(n)&&n.text.startsWith('/api/'))routes.add(n.text.split('?')[0])
   ts.forEachChild(n,visit)
  }
  visit(tree)
 }
 assert.ok(routes.size>=30,'Route inventory must include original DOMINION UI calls')
 t.diagnostic('Identified '+routes.size+' literal frontend API paths. Unmapped routes retain explicit 501 responses; route completion is tracked separately.')
})
