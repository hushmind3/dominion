import test from 'node:test'
import assert from 'node:assert/strict'
import {isSkillActive,toggledSkill} from '../src/features/skills/status.ts'

test('approved and already-active skills remain executable',()=>{
 assert.equal(isSkillActive({enabled:true,status:'approved'}),true)
 assert.equal(isSkillActive({enabled:true,status:'active'}),true)
 assert.equal(isSkillActive({enabled:true}),true)
})
test('enabled draft is not executable and can be approved from the UI',()=>{
 const legacy={id:'imported',name:'Review',enabled:true,status:'draft'}
 assert.equal(isSkillActive(legacy),false)
 const activated=toggledSkill(legacy)
 assert.deepEqual(activated,{...legacy,enabled:true,status:'approved'})
 assert.equal(isSkillActive(activated),true)
 assert.equal(isSkillActive(legacy),false)
})
test('deactivation revokes approval while preserving the rest of the record',()=>{
 const active={id:'a',instructions:'Do task',enabled:true,status:'approved',path:'/skills/a'}
 assert.deepEqual(toggledSkill(active),{...active,enabled:false,status:'draft'})
 for(const status of ['draft','archived','deleted','superseded']){
   assert.equal(isSkillActive({enabled:true,status}),false)
 }
})
