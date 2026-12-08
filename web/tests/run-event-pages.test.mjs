import test from 'node:test'
import assert from 'node:assert/strict'
import {mergeRunEventRows,runPageWasRestored} from '../src/runEventPages.ts'

test('same-run journal pagination is stable and idempotent',()=>{
 const prior=[{seq:10,status:'running'},{seq:20,status:'running'}]
 assert.deepEqual(mergeRunEventRows(prior,[{seq:20,status:'running'},{seq:25,status:'completed'}]),
  [{seq:10,status:'running'},{seq:20,status:'running'},{seq:25,status:'completed'}])
 assert.equal(runPageWasRestored(20,25),false)
})

test('restored database never mixes new low sequence events with old proof',()=>{
 const stale=[{seq:700,status:'started'},{seq:701,status:'completed'}]
 assert.equal(runPageWasRestored(701,2),true)
 assert.deepEqual(mergeRunEventRows(stale,[{seq:1,status:'running'},{seq:2,status:'failed'}],true),
  [{seq:1,status:'running'},{seq:2,status:'failed'}])
 assert.equal(runPageWasRestored(0,0),false)
})
