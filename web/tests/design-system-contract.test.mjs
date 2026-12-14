// DOMINION-INSTRUCTIONS-v24: React component UI, Tailwind CSS 4 as the
// design-system authority. A browser regression suite covers rendered flows.
import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync,readdirSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {join,relative} from 'node:path'

const root=fileURLToPath(new URL('../src/',import.meta.url))
const read=path=>readFileSync(join(root,path),'utf8')
function files(directory){
 return readdirSync(directory,{withFileTypes:true}).flatMap(entry=>{
  const path=join(directory,entry.name)
  return entry.isDirectory()?files(path):[path]
 })
}
const ownFiles=files(root).map(path=>relative(root,path).split('\\').join('/'))
const components=ownFiles.filter(path=>/\.tsx?$/.test(path))
const css=ownFiles.filter(path=>path.endsWith('.css')&&path!=='design-system/tokens.css')
const theme=read('design-system/tokens.css')
const appCss=read('theme.css')
const tokens=new Map([...theme.matchAll(/--color-([\w-]+):\s*(#[\da-fA-F]{6})\s*;/g)].map(m=>[m[1],m[2]]))

test('Tailwind 4 owns the palette and app CSS stays at entry/base level',()=>{
 assert.ok(tokens.size>=40,'semantic palette is missing')
 assert.match(appCss,/@import "tailwindcss"/)
 assert.match(appCss,/@import "\.\/design-system\/tokens\.css"/)
 assert.doesNotMatch(appCss,/@layer components\s*\{/)
 // Raw CSS is limited to the Tailwind entry and the token source; feature
 // screens are React + Tailwind components, external code is not vendored.
 assert.deepEqual(ownFiles.filter(path=>path.endsWith('.css')).sort(),
  ['design-system/tokens.css','theme.css'])
 assert.ok(!ownFiles.some(path=>path.includes('/vendor/')||path.startsWith('vendor/')),
  'vendored third-party code must not return; use its API instead')
 assert.match(appCss,/@layer theme, base, components, utilities/)
 assert.ok(theme.includes('--text-ui-xs: 12px;'))
 assert.ok(theme.includes('--text-ui-body: 15px;'))
})

test('all app-owned TSX and feature styles avoid inline hex/RGB design constants',()=>{
 assert.ok(components.length>=65,'UI source census unexpectedly shrank')
 for(const path of [...components,...css]){
  const source=read(path)
  assert.doesNotMatch(source,/#[\da-fA-F]{3,8}\b/,path+' contains a literal hex color outside theme')
  assert.doesNotMatch(source,/rgba?\(\s*\d/,path+' contains a literal RGB color outside theme')
  if(path.endsWith('.tsx')) assert.doesNotMatch(source,/text-\[\d+px\]/,path+' bypasses typography roles')
  if(path.endsWith('.css')) assert.doesNotMatch(source,/font-size:\s*\d+px\b/,path+' bypasses typography roles')
 }
})

test('semantic action and readable foreground tokens meet minimum contrast',()=>{
 const rgb=hex=>[1,3,5].map(i=>parseInt(hex.slice(i,i+2),16)/255)
 const luminance=hex=>rgb(hex).map(v=>v<=.04045?v/12.92:((v+.055)/1.055)**2.4).reduce((sum,v,i)=>sum+v*[.2126,.7152,.0722][i],0)
 const contrast=(a,b)=>{const x=luminance(a),y=luminance(b);return (Math.max(x,y)+.05)/(Math.min(x,y)+.05)}
 for(const name of ['brand','brand-hover','ink','ink-soft','ink-muted','muted','muted-strong','muted-placeholder','feature-info-ink','feature-teal-ink','feature-gold-ink','status-warning-ink','status-danger']){
  assert.ok(tokens.has(name),'missing design role '+name)
  assert.ok(contrast(tokens.get(name),tokens.get('surface'))>=4.5,name+' lacks 4.5:1 contrast on the app surface')
 }
})

test('shared components consume semantic roles rather than fixed palette literals',()=>{
 const primitives=read('components/Primitives.tsx')
 const shell=read('components/WorkspaceShell.tsx')
 assert.match(primitives,/bg-brand/)
 assert.match(primitives,/text-ink-/)
 assert.match(read('components/UI.tsx'),/shadow-panel/)
 assert.match(shell,/bg-brand/)
 assert.match(shell,/shadow-nav-active/)
 assert.doesNotMatch(primitives,/\[#[\da-fA-F]+\]/)
})
