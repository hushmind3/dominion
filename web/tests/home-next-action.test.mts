import test from 'node:test'
import assert from 'node:assert/strict'
import {selectHomeNextAction} from '../src/pages/home/nextAction.ts'

test('home triages pending owner approvals before less urgent failed work',()=>{
 const action=selectHomeNextAction([{enabled:true}],[
  {status:'failed',createdAt:'2026-11-29T12:00:00Z'},
  {status:'needs_review',createdAt:'2026-11-27T12:00:00Z'}
 ])
 assert.equal(action.page,'activity')
 assert.equal(action.kind,'review')
})
test('home never claims success for failed or interrupted executions',()=>{
 for(const status of ['failed','error','interrupted']){
  assert.equal(selectHomeNextAction([{enabled:true}],[{status}]).kind,'failed')
 }
})
test('active work takes priority over creating a new chat task',()=>{
 const action=selectHomeNextAction([{enabled:true}],[{status:'running'}])
 assert.equal(action.kind,'running')
 assert.equal(action.page,'activity')
})
test('no enabled models prompts setup, while configured idle installations go to chat',()=>{
 assert.equal(selectHomeNextAction([],[]).page,'models')
 assert.equal(selectHomeNextAction([{enabled:false}],[]).page,'models')
 assert.equal(selectHomeNextAction([{enabled:true}],[]).page,'chat')
 assert.equal(selectHomeNextAction([{enabled:true}],[{status:'completed'}]).kind,'start')
})
test('home does not mutate persistent jobs or provider input while ranking',()=>{
 const providers=[{enabled:true}],jobs=[{status:'completed',createdAt:'2026-11-29'},
  {status:'running',createdAt:'2026-11-30'}]
 const old=JSON.stringify({providers,jobs})
 assert.equal(selectHomeNextAction(providers,jobs).kind,'running')
 assert.equal(JSON.stringify({providers,jobs}),old)
})
