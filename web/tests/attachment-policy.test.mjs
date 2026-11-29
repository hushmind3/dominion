import {test} from 'node:test'
import assert from 'node:assert/strict'
import {selectAttachments,supportsAttachment,maxAttachmentBytes,maxAttachmentBatchBytes,maxAttachmentFiles} from '../src/features/chat/attachmentPolicy.ts'

const file=(name='photo.png',size=1000,type='image/png',lastModified=123)=>({name,size,type,lastModified})

test('private chats accept text and images while rooms accept only images',()=>{
 assert.equal(supportsAttachment(file('task.ts',32,'text/plain'),'chat'),true)
 assert.equal(supportsAttachment(file('task.ts',32,'text/plain'),'room'),false)
 assert.equal(supportsAttachment(file('image.gif',32,'image/gif'),'room'),true)
 assert.equal(supportsAttachment(file('payload.exe',32,'application/octet-stream'),'chat'),false)
 assert.equal(selectAttachments([], [file('payload.exe',100,'application/octet-stream')],'chat').error,'type')
})

test('both chat and room enforce per-file, total and item-count limits before preview allocation',()=>{
 assert.equal(selectAttachments([], [file('large.png',maxAttachmentBytes+1)],'room').error,'file-size')
 assert.equal(selectAttachments([], [file('large.png',maxAttachmentBytes+1)],'chat').error,'file-size')
 assert.equal(selectAttachments(Array.from({length:maxAttachmentFiles},(_,i)=>file('old'+i+'.png')), [file('new.png')], 'room').error,'count')
 const existing=[file('a.png',maxAttachmentBytes),file('b.png',maxAttachmentBytes, 'image/png',124),file('c.png',maxAttachmentBytes, 'image/png',125)]
 assert.equal(existing.reduce((sum,item)=>sum+item.size,0),maxAttachmentBatchBytes)
 assert.equal(selectAttachments(existing,[file('d.png',1)],'chat').error,'total-size')
})

test('adding same file again is a no-op while new files remain selectable',()=>{
 const existing=[file('photo.png',100,'image/png',100)]
 const again=[file('photo.png',100,'image/png',100),file('different.png',100,'image/png',101)]
 assert.deepEqual(selectAttachments(existing,again,'room'),{files:[again[1]],error:null})
 assert.deepEqual(selectAttachments(existing,[again[0]],'chat'),{files:[],error:null})
})
