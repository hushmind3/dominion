import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {dirname,resolve} from 'node:path'

const root=resolve(dirname(fileURLToPath(import.meta.url)),'..')
const rich=readFileSync(resolve(root,'src/components/ChatRichText.tsx'),'utf8')

test('model markdown never auto-loads external images',()=>{
 // Image syntax is matched explicitly and rendered as a blocked placeholder,
 // never as an <img> the browser would fetch (URL-carried exfiltration).
 assert.match(rich,/!\\\[/)
 assert.match(rich,/외부 이미지 차단됨/)
 assert.doesNotMatch(rich,/<img/)
})

test('links show their destination host before the click',()=>{
 assert.match(rich,/title=\{href\}/)
 assert.match(rich,/new URL\(href\)\.host/)
})
