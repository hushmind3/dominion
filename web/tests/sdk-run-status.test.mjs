import test from 'node:test'
import assert from 'node:assert/strict'
import {sdkRunCategory} from '../src/utils/sdkRunStatus.ts'

test('live SDK runs are active until they require owner intervention',()=>{
 for(const status of ['queued','running','planning'])assert.equal(sdkRunCategory(status),'active')
 for(const status of ['awaiting_approval','needs_review','interrupted','in_doubt','failed','exhausted'])
  assert.equal(sdkRunCategory(status),'attention')
})
test('only actual completed SDK runs appear under the completed filter',()=>{
 assert.equal(sdkRunCategory('completed'),'complete')
 assert.equal(sdkRunCategory('cancelled'),'stopped')
 assert.equal(sdkRunCategory('denied'),'stopped')
 assert.equal(sdkRunCategory('unrecognized'),'other')
})
