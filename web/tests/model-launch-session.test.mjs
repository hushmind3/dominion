import {test} from 'node:test'
import assert from 'node:assert/strict'
import {parsePendingLaunch,parsePendingEngineLaunch,readPendingLaunch,readPendingEngineLaunch,launchKey,engineLaunchKey} from '../src/features/models/modelLaunchSession.ts'

const now=Date.UTC(2026,10,30,0,0,0)
const model={jobId:'job-1',repo:'org/model',optionId:'q4',revision:'revision-1',createdAt:now-1000}
const engine={id:'model-1',from:'search',createdAt:now-1000}

test('resume only a specific unexpired model download',()=>{
 assert.deepEqual(parsePendingLaunch(JSON.stringify(model),now),model)
 assert.deepEqual(parsePendingEngineLaunch(JSON.stringify(engine),now),engine)
 assert.equal(parsePendingLaunch(JSON.stringify({...model,createdAt:now+1}),now),null)
 assert.equal(parsePendingLaunch(JSON.stringify({...model,createdAt:now-86400000}),now),null)
 assert.equal(parsePendingLaunch(JSON.stringify({...model,jobId:''}),now),null)
 assert.equal(parsePendingLaunch('{broken',now),null)
})
test('retry selection rejects malformed engines and non-finite timestamps',()=>{
 assert.equal(parsePendingEngineLaunch(JSON.stringify({...engine,from:'settings'}),now),null)
 assert.equal(parsePendingEngineLaunch(JSON.stringify({...engine,createdAt:'yesterday'}),now),null)
 assert.equal(parsePendingEngineLaunch(JSON.stringify({...engine,id:''}),now),null)
 assert.equal(parsePendingEngineLaunch('{broken',now),null)
})
test('expired session state is cleaned up without throwing from blocked storage',()=>{
 const values=new Map([[launchKey,'{broken'],[engineLaunchKey,JSON.stringify({...engine,createdAt:0})]])
 const fake={getItem:key=>values.get(key)||null,removeItem:key=>values.delete(key)}
 assert.equal(readPendingLaunch(fake),null)
 assert.equal(readPendingEngineLaunch(fake),null)
 assert.equal(values.size,0)
 const blocked={getItem:()=>{throw new Error('blocked')},removeItem:()=>{throw new Error('blocked')}}
 assert.equal(readPendingLaunch(blocked),null)
 assert.equal(readPendingEngineLaunch(blocked),null)
})
