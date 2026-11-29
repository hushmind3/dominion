import {test} from 'node:test'
import assert from 'node:assert/strict'
import {nativeAgentProviderEligible} from '../src/utils/nativeAgentProvider.ts'
const provider=(patch={})=>({id:'p',name:'Test',baseUrl:'http://localhost:1/v1',kind:'ollama',enabled:true,model:'local-model',...patch})
test('Native UI excludes providers the Rust native tool entry point explicitly rejects',()=>{
 assert.equal(nativeAgentProviderEligible(provider()),true)
 assert.equal(nativeAgentProviderEligible(provider({kind:'cli'})),false)
 assert.equal(nativeAgentProviderEligible(provider({toolMode:'compat'})),false)
 assert.equal(nativeAgentProviderEligible(provider({enabled:false})),false)
 assert.equal(nativeAgentProviderEligible(provider({capabilities:{toolCalling:false}})),false)
 assert.equal(nativeAgentProviderEligible(provider({capabilities:{tools:false}})),false)
 assert.equal(nativeAgentProviderEligible(provider({modelCapabilities:{'local-model':{toolCalling:false}}})),false)
 assert.equal(nativeAgentProviderEligible(provider({kind:'codex'})),false)
 assert.equal(nativeAgentProviderEligible(provider({kind:'codex',accountId:'owner-oauth'})),true)
 assert.equal(nativeAgentProviderEligible(provider({modelCapabilities:{'other-model':{toolCalling:false}}})),true)
 assert.equal(nativeAgentProviderEligible(provider({capabilities:{toolCalling:false},modelCapabilities:{'local-model':{toolCalling:true}}})),true)
 assert.equal(nativeAgentProviderEligible(provider({capabilities:{toolCalling:true},modelCapabilities:{'local-model':{tools:false}}})),false)
})
