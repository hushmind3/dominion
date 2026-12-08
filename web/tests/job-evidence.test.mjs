import {test} from 'node:test'
import assert from 'node:assert/strict'
import {nativeExecutionIdFromJob,safeJobResult,jobStatusIsNotProof} from '../src/jobEvidence.ts'

test('native execution proof is scoped to a real prompt result, never arbitrary job IDs',()=>{
 assert.equal(nativeExecutionIdFromJob({kind:'prompt',result:{executionId:'run-1',sessionId:'chat'}}),'run-1')
 assert.equal(nativeExecutionIdFromJob({kind:'prompt',result:{resumedExecutionId:'run-restored'}}),'run-restored')
 assert.equal(nativeExecutionIdFromJob({kind:'prompt',promptState:{result:{executionId:'run-persisted'}}}),'run-persisted')
 for(const job of [
  {kind:'team',result:{executionId:'team-run'}},
  {kind:'prompt',result:{externalRunId:'ext-1'}},
  {kind:'prompt',result:{sessionId:'chat-1'}},
  {kind:'prompt',result:{executionId:'\ninvalid'}},
  {kind:'prompt',result:{executionId:34}},
  {kind:'prompt',result:'complete'}
 ])assert.equal(nativeExecutionIdFromJob(job),null)
})
test('completed prompt jobs are not automatically independently verified',()=>{
 assert.equal(jobStatusIsNotProof({kind:'prompt',status:'completed'}),true)
 assert.equal(jobStatusIsNotProof({kind:'prompt',status:'running'}),false)
 assert.equal(jobStatusIsNotProof({kind:'team',status:'completed'}),false)
})
test('job result views redact raw keys and inline tokens',()=>{
 const result=safeJobResult({token:'secret-key',output:'Authorization: Bearer TOP.SECRET',
  args:{command:'curl --password "DO_NOT_LEAK" https://user:password@server.local/?token=URI_SECRET'}})
 for(const secret of ['secret-key','TOP.SECRET','DO_NOT_LEAK','password@','URI_SECRET'])
  assert.ok(!result.includes(secret),'private job receipt leaked '+secret)
 assert.match(result,/\[redacted\]/)
 assert.equal(safeJobResult('Authorization: Bearer SECRET'),'Authorization: [redacted]')
})
