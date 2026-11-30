import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'
import ts from 'typescript'

const file=fileURLToPath(new URL('../src/hooks/useJob.ts',import.meta.url))
const compiled=ts.transpileModule(readFileSync(file,'utf8'),{
 compilerOptions:{module:ts.ModuleKind.CommonJS,target:ts.ScriptTarget.ES2022}
}).outputText
const output={}
new Function('require','exports',compiled)(name=>{
 if(name==='react')return {useEffect:()=>{}}
 if(name==='./useRemote')return {useRemote:()=>{}}
 throw Error('Unexpected module '+name)
},output)
const {jobFinished}=output

test('all durable job outcomes stop completion polling',()=>{
 for(const status of [
  'completed','answered_verified','answered_unverified','failed',
  'cancelled','needs_review','interrupted','budget_exceeded',
  'uncertain','exhausted','denied'
 ])assert.equal(jobFinished(status),true,status)
})

test('queued/running/approval-wait work remains eligible for updates',()=>{
 for(const status of [
  undefined,'queued','running','planning','waiting','pending',
  'waiting_for_approval','unknown'
 ])assert.equal(jobFinished(status),false,String(status))
})

test('live jobs subscribe to scoped SSE updates with a slow offline-only poll',()=>{
 const source=readFileSync(file,'utf8')
 assert.match(source,/useRemote<T \| null>\(endpoint, null, true\)/)
 assert.match(source,/\}, 12000\)/)
 assert.doesNotMatch(source,/\}, 1800\)/)
})
