import test from 'node:test'
import assert from 'node:assert/strict'
import {newestFirst} from '../src/utils/taskHistory.ts'

test('newest durable jobs are visible first regardless of database row order',()=>{
 const input=[
  {id:'old',createdAt:'2026-10-01T00:00:00Z'},
  {id:'new',queuedAt:'2026-11-30T09:00:00Z'},
  {id:'middle',queuedAt:'2026-11-17T10:00:00Z'}
 ]
 assert.deepEqual(newestFirst(input).map(item=>item.id),['new','middle','old'])
 assert.deepEqual(input.map(item=>item.id),['old','new','middle'])
})
test('same-timestamp and legacy rows remain deterministically ordered',()=>{
 const input=[{id:'b'},{id:'a'}, {id:'z',createdAt:'bad'}, {id:'new',startedAt:'2026-11-30T00:00:00Z'}]
 assert.deepEqual(newestFirst(input).map(item=>item.id),['new','a','b','z'])
})
