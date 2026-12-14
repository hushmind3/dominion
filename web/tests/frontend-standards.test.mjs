// Fast source-contract gate; browser-native-ux covers actual interactions.
import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'

const source=path=>readFileSync(fileURLToPath(new URL('../'+path,import.meta.url)),'utf8')
const connections=source('src/pages/Channels.tsx')
const extensions=source('src/pages/Market.tsx')
const app=source('src/App.tsx')
const primitives=source('src/components/Primitives.tsx')
const theme=source('src/theme.css')
const chatClasses=source('src/components/chat/uiClasses.ts')
const locale=source('src/i18n/index.ts')
const dialog=source('src/components/Dialog.tsx')
const tokens=source('src/design-system/tokens.css')

test('market tabs mount the requested view without vendored plugin CSS',()=>{
 assert.doesNotMatch(connections,/ExtensionsPage|SdkIntegrationPanel/)
 assert.match(extensions,/type Tab='browse'\|'skills'\|'tools'\|'trends'\|'installed'/)
 assert.match(extensions,/initialInstalledOnly/)
 assert.doesNotMatch(extensions,/dominion-plugin-workspace|plugin-workspace\.css/)
 assert.match(app,/page==='market'/)
 assert.match(app,/data-page=\{page\}/)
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
 assert.match(chatClasses,/placeholder:text-muted-placeholder/)
 // Token value itself, not a remembered palette: placeholder grey
 // must stay readable on white and on the soft surface alike.
 assert.match(tokens,/--color-muted-placeholder:\s*#6B6B6B;/)
 assert.ok(contrast('#6B6B6B','#FFFFFF')>=4.5,'light-surface placeholder contrast')
 assert.ok(contrast('#6B6B6B','#F7F7F6')>=4.5,'muted-surface placeholder contrast')
})

test('CSS-first brand and readable caption tokens are explicitly defined',()=>{
 assert.match(theme,/@import "\.\/design-system\/tokens\.css"/)
 // White/black consumer palette is canonical (front loop 865a85d
 // replaced the beige/brown one); explicit tokens + contrast stay.
 assert.match(tokens,/--color-brand:\s*#171717;/)
 assert.match(tokens,/--color-muted:\s*#737373;/)
 assert.ok(contrast('#171717','#FFFFFF')>=4.5,'white labels on brand buttons')
})
