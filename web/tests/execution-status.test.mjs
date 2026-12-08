import test from 'node:test'
import assert from 'node:assert/strict'
import {completionEvidence} from '../src/executionStatus.ts'
test('saved replies do not masquerade as verified task outcomes',()=>{
 assert.deepEqual(completionEvidence({status:'completed',taskOutcome:'answered_unverified',verified:false},'ko'),{label:'응답 저장 · 미검증',kind:'answer'})
 assert.equal(completionEvidence({status:'completed',taskOutcome:'succeeded',verified:true},'ko')?.kind,'verified')
 assert.equal(completionEvidence({status:'completed',acceptancePassed:true},'en')?.kind,'unverified')
 assert.equal(completionEvidence({status:'completed',verified:true,taskOutcome:'failed'},'ko')?.kind,'unverified')
 assert.equal(completionEvidence({status:'completed',verified:true},'en')?.kind,'unverified')
 assert.equal(completionEvidence({status:'completed'},'ko')?.kind,'unverified')
 assert.equal(completionEvidence({status:'running',verified:true},'ko'),null)
 assert.equal(completionEvidence({status:'failed',verified:true},'en'),null)
})
