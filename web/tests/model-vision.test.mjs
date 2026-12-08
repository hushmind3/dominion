import test from 'node:test'
import assert from 'node:assert/strict'
import {declaredImageSupport} from '../src/utils/modelVision.ts'

test('endpoint-specific denial overrides otherwise declared image support',()=>{
 const provider={
  baseUrl:'https://models.example/v1',capabilities:{vision:true},
  modelCapabilities:{visual:{vision:true}},
  endpointModelCapabilities:{'https://models.example/v1':{visual:{vision:false}}}
 }
 assert.equal(declaredImageSupport(provider,'visual'),false)
 assert.equal(declaredImageSupport({...provider,endpointModelCapabilities:{}},'visual'),true)
})
test('unknown image capability is not guessed from provider or model name',()=>{
 assert.equal(declaredImageSupport({model:'vision-pro'},'vision-pro'),false)
 assert.equal(declaredImageSupport({capabilities:{images:true}},'vision-pro'),true)
 assert.equal(declaredImageSupport({modelCapabilities:{v1:{images:true}}},'v1'),true)
 assert.equal(declaredImageSupport({capabilities:{vision:true}},''),false)
})
