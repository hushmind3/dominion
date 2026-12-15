import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {resolve,dirname} from 'node:path'

const dir=dirname(fileURLToPath(import.meta.url))
const chat=readFileSync(resolve(dir,'../src/pages/Chat.tsx'),'utf8')
const rooms=readFileSync(resolve(dir,'../src/pages/Rooms.tsx'),'utf8')
const models=readFileSync(resolve(dir,'../src/pages/Models.tsx'),'utf8')
const api=readFileSync(resolve(dir,'../src/api.ts'),'utf8')

test('private chat uploads selected images and forwards their ids',()=>{
 assert.match(chat,/uploadAttachment\(\{sessionId:/)
 assert.match(chat,/attachmentIds/)
 assert.match(chat,/type="file"/)
 assert.match(chat,/accept=\{ATTACH_ALLOWED\.join\(','\)\}/)
 assert.match(chat,/removeImage\(item\.key\)/)
})

test('room chat uploads by room and forwards attachment ids',()=>{
 assert.match(rooms,/uploadAttachment\(\{roomId:room\.id\}/)
 assert.match(rooms,/attachmentIds/)
 assert.match(rooms,/type="file"/)
 assert.match(rooms,/accept=\{ROOM_ATTACH_ALLOWED\.join\(','\)\}/)
})

test('clipboard images paste into both composers as attachments',()=>{
 assert.match(chat,/onPaste=\{onPasteImages\}/)
 assert.match(chat,/clipboardImageFiles\(event\.clipboardData\)/)
 assert.match(chat,/event\.preventDefault\(\)/)
 assert.match(rooms,/onPaste=\{onPasteImages\}/)
 assert.match(rooms,/clipboardImageFiles\(event\.clipboardData\)/)
})

test('room turns carry the owner images into every speaker',()=>{
 const rooms_gate=readFileSync(resolve(dir,'../../src/addons/integrations/rooms.rs'),'utf8')
 assert.match(rooms_gate,/attachment_ids: attachment_ids\.clone\(\)/)
 assert.match(rooms_gate,/crate::engine::attachments::ids\(value\)/)
})

test('the provider dialog persists the image declaration',()=>{
 assert.match(models,/'models\.dlg\.vision'/)
 assert.match(models,/capabilities:\{\.\.\.\(\(edit\?\.capabilities/)
 assert.match(models,/checked=\{vision\}/)
})

test('uploads always go through the verified attachment endpoint',()=>{
 assert.equal((api.match(/\/api\/attachments/g)||[]).length,1)
})

test('vision warning blocks unsupported image requests before creating new sessions',()=>{
 assert.match(chat,/pendingImages\.length&&!supportsImages/)
 assert.match(chat,/setError\(t\('chat\.visionRequired'\)\)/)
 assert.match(chat,/declaredImageSupport\(selectedProvider,model\)/)
 assert.match(chat,/setRoute\(imageProvider\.id,imageProvider\.model\)/)
})
