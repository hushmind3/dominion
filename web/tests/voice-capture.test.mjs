import test from 'node:test'
import assert from 'node:assert/strict'
import {encodePcm16Wav} from '../src/components/voiceCapture.ts'

async function wav(input, rate){
 const bytes=await encodePcm16Wav(new Float32Array(input),rate).arrayBuffer()
 return new DataView(bytes)
}

test('produces 16 kHz signed PCM mono WAV with correct RIFF/data lengths',async()=>{
 const view=await wav([0,0.5,-0.5,1,-1],16000)
 assert.equal(view.byteLength,54)
 assert.equal(view.getUint32(4,true),46)
 assert.equal(view.getUint16(20,true),1)
 assert.equal(view.getUint16(22,true),1)
 assert.equal(view.getUint32(24,true),16000)
 assert.equal(view.getUint32(28,true),32000)
 assert.equal(view.getUint16(34,true),16)
 assert.equal(view.getUint32(40,true),10)
 assert.equal(view.getInt16(44,true),0)
 assert.equal(view.getInt16(46,true),16384)
 assert.equal(view.getInt16(48,true),-16384)
 assert.equal(view.getInt16(50,true),32767)
 assert.equal(view.getInt16(52,true),-32768)
})

test('downsamples intervals rather than selecting aliased single samples',async()=>{
 const view=await wav([1,-1,0,1,-1,0],48000)
 assert.equal(view.byteLength,48)
 assert.equal(view.getInt16(44,true),0)
 assert.equal(view.getInt16(46,true),0)
})

test('rejects invalid sample rates',()=>{
 assert.throws(()=>encodePcm16Wav(new Float32Array([1]),0),RangeError)
 assert.throws(()=>encodePcm16Wav(new Float32Array([1]),Infinity),RangeError)
})

import {SilenceEndpoint} from '../src/components/voiceCapture.ts'

test('silence endpoint ends turn after speech plus ~900ms quiet, not before',()=>{
 const rate=16000
 const loud=new Float32Array(rate/10).fill(0.2) // 100ms speech
 const quiet=new Float32Array(rate/10) // 100ms silence
 const ep=new SilenceEndpoint()
 // Silence before any speech never ends the turn.
 for(let i=0;i<20;i++)assert.equal(ep.feed(quiet,rate),false)
 // 300ms speech is below the minimum; following silence must not end it.
 for(let i=0;i<3;i++)assert.equal(ep.feed(loud,rate),false)
 for(let i=0;i<20;i++)assert.equal(ep.feed(quiet,rate),false)
 // Enough speech, then silence: ends at 900ms, and speech resets the clock.
 const ep2=new SilenceEndpoint()
 for(let i=0;i<5;i++)ep2.feed(loud,rate)
 for(let i=0;i<8;i++)assert.equal(ep2.feed(quiet,rate),false)
 assert.equal(ep2.feed(loud,rate),false)
 for(let i=0;i<8;i++)assert.equal(ep2.feed(quiet,rate),false)
 assert.equal(ep2.feed(quiet,rate),true)
})
