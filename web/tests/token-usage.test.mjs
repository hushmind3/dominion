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
 // One unreported helper call must not hide the bounded fresh total.
 assert.equal(sessionFreshTokens({promptTokens:913203,cachedPromptTokens:null,uncachedPromptTokens:null,reportedCachedPromptTokens:803840,freshTokens:121835,completionTokens:12472,totalTokens:925675,calls:24,estimatedCalls:0}),121835)
 // Without any cache or fresh figure the raw provider total stays visible.
 assert.equal(sessionFreshTokens({promptTokens:1500,cachedPromptTokens:null,uncachedPromptTokens:null,completionTokens:70,totalTokens:1570,calls:2,estimatedCalls:0}),undefined)
})

test('execution records show fresh prompt and output tokens when measured',()=>{
 assert.equal(executionFreshTokens({tokens:469888,inputContext:{providerNewPromptTokens:34056,providerOutputTokens:2424}}),36480)
 assert.equal(executionFreshTokens({tokens:469888,inputContext:{providerNewPromptTokens:null,providerOutputTokens:null}}),469888)
 assert.equal(executionFreshTokens({tokens:11}),11)
})
