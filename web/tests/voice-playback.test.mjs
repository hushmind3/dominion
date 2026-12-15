import test from 'node:test'
import assert from 'node:assert/strict'
import {claimExclusivePlayback,splitSpeechText} from '../src/components/voicePlayback.ts'

test('only one playback owner exists, and a stale release cannot stop a new owner',()=>{
 const events=[]
 const releaseA=claimExclusivePlayback(()=>events.push('stop-a'))
 const releaseB=claimExclusivePlayback(()=>events.push('stop-b'))
 assert.deepEqual(events,['stop-a'])
 releaseA()
 const releaseC=claimExclusivePlayback(()=>events.push('stop-c'))
 assert.deepEqual(events,['stop-a','stop-b'])
 releaseC()
 const releaseD=claimExclusivePlayback(()=>events.push('stop-d'))
 assert.deepEqual(events,['stop-a','stop-b'])
 releaseB()
 releaseD()
})

test('speech chunks respect codepoint limits and preserve all words',()=>{
 const source='한글과 emoji 🎙️ sentence. '.repeat(120)
 const chunks=splitSpeechText(source,64)
 assert.ok(chunks.length>2)
 assert.ok(chunks.every(chunk=>Array.from(chunk).length<=64))
 assert.equal(chunks.join(' ').replace(/\s+/g,' '),source.trim().replace(/\s+/g,' '))
})

test('splits long non-whitespace text safely, without corrupting emoji',()=>{
 const source='😀'.repeat(80)
 const chunks=splitSpeechText(source,32)
 assert.equal(chunks.join(''),source)
 assert.deepEqual(chunks.map(chunk=>Array.from(chunk).length),[32,32,16])
 assert.deepEqual(splitSpeechText('  '),[])
 assert.throws(()=>splitSpeechText('abc',4),RangeError)
})

test('first speech chunk is short for fast first audio, rest stay bounded',()=>{
 const source=('첫 문장입니다. '+('긴 설명이 이어집니다. '.repeat(80)))
 const chunks=splitSpeechText(source)
 assert.ok(Array.from(chunks[0]).length<=180)
 assert.ok(chunks.slice(1).every(chunk=>Array.from(chunk).length<=600))
 assert.equal(chunks.join(' ').replace(/\s+/g,' '),source.trim().replace(/\s+/g,' '))
})
