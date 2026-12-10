import test from 'node:test'
import assert from 'node:assert/strict'
import {autoTaskRequested,routeWithTools} from '../src/conversationRouting.ts'
test('ordinary conversation does not load work tools',()=>{
 for(const input of ['안녕하세요','코딩이란 뭐야?','검색 엔진 원리를 설명해줘','같은 대화에서 이어서 답해줘'])
  assert.equal(autoTaskRequested(input),false,input)
})
test('natural Korean work requests do not require choosing an agent',()=>{
 for(const input of ['이 스킬 유명하더라 깔아봐라','Rust 공식 홈페이지 검색해서 알려줘','프로젝트 코드 고쳐줘','스킬 추가해','그 파일 읽어봐'])
  assert.equal(routeWithTools('auto',input,true),true,input)
})
test('conversation-only mode and disabled tools are authoritative',()=>{
 assert.equal(routeWithTools('chat','파일을 삭제해',true),false)
 assert.equal(routeWithTools('auto','검색해줘',false),false)
 assert.equal(routeWithTools('agent','파일을 수정해',false),false)
})
