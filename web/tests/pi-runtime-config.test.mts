import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync,readdirSync} from 'node:fs'
import {join} from 'node:path'
import {fileURLToPath} from 'node:url'

type FrontendPackage={scripts:Record<string,string>;description:string}
const root=fileURLToPath(new URL('../',import.meta.url))
const pkg=JSON.parse(readFileSync(join(root,'package.json'),'utf8')) as FrontendPackage
const vite=readFileSync(join(root,'vite.config.ts'),'utf8')
const api=readFileSync(join(root,'src','api.ts'),'utf8')
const bridge=readFileSync(join(root,'src','pi-web.ts'),'utf8')

test('all shipped frontend source modules are TypeScript or TSX',()=>{
  const inspect=(dir:string)=>{
    for(const entry of readdirSync(dir,{withFileTypes:true})){
      const path=join(dir,entry.name)
      if(entry.isDirectory())inspect(path)
      else if(entry.isFile()&&/\.(?:jsx?|mjs|cjs|rs)$/.test(entry.name))
        assert.fail('Non-TypeScript frontend module: '+path)
    }
  }
  inspect(join(root,'src'))
  inspect(join(root,'tests'))
})

test('all default frontend commands use Pi and never invoke Cargo',()=>{
  for(const name of ['dev','dev:server','dev:desktop','start','test','check','gate:engine']){
    assert.ok(pkg.scripts[name],'Missing frontend entrypoint '+name)
    assert.doesNotMatch(pkg.scripts[name],/\bcargo\b|Cargo\.toml/i,name+' is still Rust-dependent')
  }
})

test('Vite always connects existing TypeScript UI to the stock Pi runtime',()=>{
  assert.match(vite,/['"]\/pi-api['"]\s*:\s*piProxy/)
  assert.match(vite,/['"]import\.meta\.env\.VITE_DOMINION_PI_WEB['"]\s*:\s*JSON\.stringify\(['"]1['"]\)/)
  assert.doesNotMatch(vite,/DOMINION_API_URL|Cargo\.toml|cargo run/)
  assert.match(vite,/productMiddleware\(process\.env\.PI_CODING_AGENT_DIR\)/)
})

test('all chat and REST calls use the Pi TypeScript adapter, not Rust fallbacks',()=>{
  assert.match(bridge,/export const piWebEnabled=true as const/)
  assert.match(api,/if\(url\.startsWith\('\/api\/'\)\)return piWebFetch\(url,init\)/)
  assert.match(api,/return piWebStream\(data,onEvent,signal\)/)
  assert.doesNotMatch(api,/if\(piWebEnabled\)|\/api\/chat/)
})

test('Pi product job surfaces do not call retired SDK or Rust execution routes',()=>{
 for(const path of ['src/components/NativeAgentPanel.tsx','src/components/ExecutionMonitor.tsx','src/pages/operations/ExecutionTimeline.tsx']){
  const source=readFileSync(join(root,path),'utf8')
  assert.doesNotMatch(source,/\/api\/sdk\/runs|\/api\/executions/)
 }
})

test('capability inventory uses native Pi tools instead of retired host route',()=>{
 const bridge=readFileSync(join(root,'src','pi-web.ts'),'utf8')
 assert.match(bridge,/p==='\/api\/capabilities'/)
 assert.match(bridge,/upstream\('\/api\/tools\/settings'/)
 assert.match(bridge,/settings\.builtinTools/)
})
