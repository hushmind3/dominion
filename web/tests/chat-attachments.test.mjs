import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import {resolve,dirname} from 'node:path'

const dir=dirname(fileURLToPath(import.meta.url))
const chat=[readFileSync(resolve(dir,'../src/pages/Chat.tsx'),'utf8'),readFileSync(resolve(dir,'../src/pages/chat/contracts.ts'),'utf8'),readFileSync(resolve(dir,'../src/pages/chat/useChatPageController.ts'),'utf8'),readFileSync(resolve(dir,'../src/pages/chat/ChatPageView.tsx'),'utf8')].join('\n')
const roomsBase=readFileSync(resolve(dir,'../src/pages/Rooms.tsx'),'utf8')
const roomsParts=[readFileSync(resolve(dir,'../src/pages/rooms/RoomSettings.tsx'),'utf8'),readFileSync(resolve(dir,'../src/pages/rooms/RoomModelPicker.tsx'),'utf8'),readFileSync(resolve(dir,'../src/pages/rooms/RoomConversation.tsx'),'utf8'),readFileSync(resolve(dir,'../src/pages/rooms/RoomActivity.tsx'),'utf8')]
const rooms=roomsBase+'\n'+roomsParts.join('\n')
const dialog=readFileSync(resolve(dir,'../src/features/models/ConnectionTools.tsx'),'utf8')
const modelHub=readFileSync(resolve(dir,'../src/features/models/useModelHub.ts'),'utf8')
const api=readFileSync(resolve(dir,'../src/api/attachments.ts'),'utf8')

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

test('the extracted provider dialog keeps the vision toggle and persists its capability',()=>{
 assert.match(dialog,/'models\.dlg\.vision'/)
 assert.match(dialog,/checked=\{vision\}/)
 assert.match(modelHub,/capabilities:\{\.\.\.\(\(edit\?\.capabilities/)
 assert.match(modelHub,/setVision\(p\?\.capabilities\?\.vision===true\)/)
})

test('uploads always go through the verified attachment endpoint',()=>{
 assert.equal((api.match(/\/api\/attachments/g)||[]).length,1)
})
