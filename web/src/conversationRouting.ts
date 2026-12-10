/** Automatic mode routes explicit work requests locally, without a routing
 * model call. Explicit conversation-only mode and the tool switch stay final. */
export type ConversationMode='auto'|'chat'|'agent'
export function autoTaskRequested(input:string):boolean {
 const query=input.trim().toLowerCase().replace(/\s+/g,'')
 if(!query)return false
 if(/(?:완성시켜|완성시키|끝내|진행해|작업해|처리해|해결해|검색해|검색하|검색좀|찾아줘|찾아봐|찾아보고|알아봐|조사해|조사하|조회해|설치해|설치하|설치좀|깔아|깔고|고쳐|수정해|수정하|구현해|개발해|개발하|만들어|작성해|저장해|삭제해|지워줘|실행해|실행하|테스트해|테스트돌|빌드해|다운로드해|복사해|이동해|접속해|클릭해|위임해|배포해)/.test(query))return true
 if(/(?:파일|폴더|코드|저장소|프로젝트|스킬|플러그인|브라우저|깃허브)/.test(query)
  &&/(?:읽어|읽고|열어|확인해|검토해|검사해|추가해|연결해|적용해|완성해)/.test(query))return true
 return /\b(?:install|implement|fix|debug|deploy|download|build|search the web|look up|run tests)\b/.test(input.toLowerCase())
}
export function routeWithTools(mode:ConversationMode,input:string,toolsEnabled:boolean):boolean {
 return toolsEnabled&&(mode==='agent'||(mode==='auto'&&autoTaskRequested(input)))
}
