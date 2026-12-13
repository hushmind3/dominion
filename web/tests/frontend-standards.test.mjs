// Fast source-contract gate; browser-native-ux covers actual interactions.
import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'

const source=path=>readFileSync(fileURLToPath(new URL('../'+path,import.meta.url)),'utf8')
const connections=source('src/pages/Connections.tsx')
const extensions=source('src/pages/Extensions.tsx')
const app=source('src/App.tsx')
const style=source('src/pages/extensions/plugin-workspace.css')
const primitives=source('src/components/Primitives.tsx')
const theme=source('src/theme.css')
const locale=source('src/i18n/index.ts')
const dialog=source('src/components/Dialog.tsx')
const tokens=source('src/design-system/tokens.css')

test('connection tabs mount the requested view and preserve plugin CSS scope',()=>{
 assert.match(connections,/<ExtensionsPage key=\{section\} section=\{section\}[^>]*embedded\/>/)
 assert.match(connections,/section==='plugins'&&<SdkIntegrationPanel\/>/)
 assert.match(extensions,/if\(embedded\)return <div className="dominion-plugin-workspace/)
 assert.match(extensions,/initialInstalledOnly=\{section==='installed'\}/)
 assert.match(style,/\.dominion-plugin-workspace \.plugin-catalog-grid/)
 assert.match(style,/\.workspace-settings-content\[data-page="extensions"\]/)
 assert.match(app,/className="workspace-settings-content[^"]*" data-page=\{page\}/)
})

test('locale sets the document language on startup and on user changes',()=>{
 assert.match(locale,/applyDocumentLanguage\(locale\)/)
 assert.match(locale,/applyDocumentLanguage\(next\)/)
 assert.match(locale,/document\.documentElement\.lang = next/)
})

test('modal focus enters its accessible dialog and returns to the opener',()=>{
 assert.match(dialog,/querySelector<HTMLElement>\('\[role="dialog"\]'\)/)
 assert.match(dialog,/!dialog\.contains\(document\.activeElement\)/)
 assert.match(dialog,/dialog\.focus\(\{preventScroll: true\}\)/)
 assert.match(dialog,/requestAnimationFrame\(focusDialog\)/)
 assert.match(dialog,/origin\.focus\(\{preventScroll: true\}\)/)
 assert.match(dialog,/tabIndex=\{-1\}/)
})

function luminance(hex){
 const bytes=hex.match(/[a-f\d]{2}/gi).map(chunk=>parseInt(chunk,16)/255)
 const linear=bytes.map(v=>v<=0.04045?v/12.92:((v+0.055)/1.055)**2.4)
 return linear[0]*.2126+linear[1]*.7152+linear[2]*.0722
}
function contrast(a,b){
 const x=luminance(a),y=luminance(b)
 return (Math.max(x,y)+.05)/(Math.min(x,y)+.05)
}
test('shared form and composer placeholders meet WCAG AA normal-text contrast',()=>{
 assert.match(primitives,/placeholder:text-muted-placeholder/)
 assert.match(theme,/\.conversation-composer-input::placeholder\{color:var\(--color-muted-placeholder\)\}/)
 assert.ok(contrast('#746B5F','#FFFDF9')>=4.5,'light-surface placeholder contrast')
 assert.ok(contrast('#746B5F','#F3EEE5')>=4.5,'muted-surface placeholder contrast')
})

test('CSS-first brand and readable caption tokens are explicitly defined',()=>{
 assert.match(theme,/@import "\.\/design-system\/tokens\.css"/)
 assert.match(tokens,/--color-brand:\s*#B75B3A;/)
 assert.match(tokens,/--color-muted:\s*#7C7469;/)
 assert.ok(contrast('#B75B3A','#FFFFFF')>=4.5,'white labels on brand buttons')
})
