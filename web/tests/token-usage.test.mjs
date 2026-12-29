import test from 'node:test'
import assert from 'node:assert/strict'
import {freshUsage,sessionFreshTokens,executionFreshTokens} from '../src/utils/tokenUsage.ts'

test('headline usage counts new input and output, not repeated cache reuse',()=>{
 const measured=freshUsage({promptTokens:467464,cachedPromptTokens:433408,completionTokens:2424,totalTokens:469888,estimated:false})
 assert.equal(measured,34056+2424)
 assert.equal(freshUsage({promptTokens:100,cachedPromptTokens:0,completionTokens:10,totalTokens:110}),110)
})

test('missing or estimated cache stays on the raw provider total',()=>{
 assert.equal(freshUsage({promptTokens:100,cachedPromptTokens:null,completionTokens:10,totalTokens:110}),undefined)
 assert.equal(freshUsage({promptTokens:100,cachedPromptTokens:50,completionTokens:10,totalTokens:160,estimated:true}),undefined)
 assert.equal(sessionFreshTokens({promptTokens:900,cachedPromptTokens:700,uncachedPromptTokens:200,completionTokens:30,totalTokens:930,estimatedCalls:0}),230)
 assert.equal(sessionFreshTokens({promptTokens:900,cachedPromptTokens:700,uncachedPromptTokens:200,completionTokens:30,totalTokens:930,estimatedCalls:1}),undefined)
})

test('execution records show fresh prompt and output tokens when measured',()=>{
 assert.equal(executionFreshTokens({tokens:469888,inputContext:{providerNewPromptTokens:34056,providerOutputTokens:2424}}),36480)
 assert.equal(executionFreshTokens({tokens:469888,inputContext:{providerNewPromptTokens:null,providerOutputTokens:null}}),469888)
 assert.equal(executionFreshTokens({tokens:11}),11)
})
