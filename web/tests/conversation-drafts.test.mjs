import test from 'node:test'
import assert from 'node:assert/strict'
import {updateDraft,migrateDraft} from '../src/features/conversations/drafts.ts'

test('background failure restores only the original conversation draft',()=>{
 const drafts=new Map([['other','unrelated unsent text']])
 updateDraft(drafts,'original',previous=>previous.trim()?previous:'failed prompt')
 assert.equal(drafts.get('original'),'failed prompt')
 assert.equal(drafts.get('other'),'unrelated unsent text')
 updateDraft(drafts,'original',previous=>previous.trim()==='failed prompt'?'':previous)
 assert.equal(drafts.has('original'),false)
})
test('new conversation adoption transfers follow-up without keeping duplicate input',()=>{
 const drafts=new Map([['','follow-up'],['other','private draft']])
 migrateDraft(drafts,'created','submitted',true)
 assert.equal(drafts.get('created'),'follow-up')
 assert.equal(drafts.has(''),false)
 assert.equal(drafts.get('other'),'private draft')
})
test('late creation does not consume a different unsent draft',()=>{
 const drafts=new Map([['','different draft'],['other','private draft']])
 migrateDraft(drafts,'created','submitted',false)
 assert.equal(drafts.get(''),'different draft')
 assert.equal(drafts.has('created'),false)
 updateDraft(drafts,'','submitted')
 migrateDraft(drafts,'created','submitted',false)
 assert.equal(drafts.has(''),false)
})
test('draft restoration never overwrites a newer unsent follow-up',()=>{
 const drafts=new Map([['original','newer text']])
 updateDraft(drafts,'original',previous=>previous.trim()?previous:'failed prompt')
 assert.equal(drafts.get('original'),'newer text')
})
