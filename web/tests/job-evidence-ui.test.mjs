import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
const source=readFileSync(fileURLToPath(new URL('../src/components/JobWorkflowCard.tsx',import.meta.url)),'utf8')

test('queued job cards reveal actual native run evidence only with an execution ID',()=>{
 assert.match(source,/job\.executionId\|\|\(/)
 assert.match(source,/typeof persisted\?\.executionId==='string'/)
 assert.match(source,/\{executionId&&<div/)
 assert.match(source,/<ExecutionInsights executionId=\{executionId\} compact\/>/)
 assert.match(source,/<RunEventTimeline executionId=\{executionId\}\/>/)
 assert.doesNotMatch(source,/executionId\s*=\s*job\.id/)
})
