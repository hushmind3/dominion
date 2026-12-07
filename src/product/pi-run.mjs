// One submitted product turn -> one native Pi prompt. No independent model
// requests, tool loop, retries, compaction or session-file writer.
import {nativeReceipts} from './verification.mjs'
import {setTimeout as delay} from 'node:timers/promises'
const fail=(status,message)=>Object.assign(Error(message),{status})
export function createPiProductClient(port=Number(process.env.DOMINION_PI_WEB_PORT||30141)){
 if(!Number.isInteger(port)||port<1024||port>65535)throw Error('Invalid Pi port')
 const origin='http://127.0.0.1:'+port
 async function call(path,body,method=body===undefined?'GET':'POST',signal){
  const r=await fetch(origin+path,{method,headers:{origin,...(body!==undefined?{'content-type':'application/json'}:{})},...(body!==undefined?{body:JSON.stringify(body)}:{}),signal:signal?AbortSignal.any([signal,AbortSignal.timeout(30000)]):AbortSignal.timeout(30000),redirect:'error'})
  const d=await r.json();if(!r.ok||d.error)throw fail(r.status>=400?r.status:502,String(d.error||'Pi HTTP '+r.status));return d
 }
 const agent=id=>'/api/agent/'+encodeURIComponent(id)
 const command=async(id,body,signal)=>{const d=await call(agent(id),body,'POST',signal);if(d.success!==true)throw fail(502,'Pi 명령이 승인되지 않았습니다.');return d.data}
 const cwd=async(value)=>{const path=value||(await call('/api/default-cwd',{})).cwd;const d=await call('/api/cwd/validate',{cwd:path});if(!d.success||!d.cwd)throw fail(400,'Pi 작업 폴더 확인 실패');return d.cwd}
 async function catalog(dir){
  const [p,m]=await Promise.all([call('/api/subagents/profiles?cwd='+encodeURIComponent(dir)),call('/api/models?cwd='+encodeURIComponent(dir))])
  if(m.modelError)throw fail(502,m.modelError)
  return {agents:p.profiles.map(a=>{const selected=m.modelList.find(x=>a.model===x.provider+'/'+x.id||a.model===x.id);return {id:a.scope+':'+a.name,name:a.displayName||a.name,description:a.description,systemPrompt:a.systemPrompt,enabled:a.enabled,providerId:selected?.provider||'',model:selected?.id||'',reasoningEffort:a.thinking==='off'?'none':a.thinking,profile:a}}),models:m.modelList}
 }
 const snapshot=id=>call('/api/sessions/'+encodeURIComponent(id)+'?tail=1000&tree=summary')
 const lease=id=>call(agent(id)+'/lease',{})
 const abort=id=>command(id,{type:'abort'})
 async function run({dir,model,thinking,toolsEnabled=false,toolNames,strictTools=false,requiredTools=[],sessionId,prompt,images=[],onSession=()=>{},signal,onPoll=()=>{}}){
  let id=sessionId,baseline=0,baselineReplies=0,baselineUsers=0
  const selection=toolsEnabled?(Array.isArray(toolNames)?{toolNames}:{}):{toolNames:[]}
  if(signal?.aborted)throw signal.reason
  if(id){
   const state=await lease(id);if(state.running||state.subagentsActive||state.awaitingInput)throw fail(409,'Pi 세션이 이미 사용 중입니다.')
   const old=await snapshot(id);baseline=Number(old.stats?.tokens?.total||0);baselineReplies=Number(old.stats?.assistantMessages||0);baselineUsers=Number(old.stats?.userMessages||0)
   if(model?.providerId&&model.model)await command(id,{type:'set_model',provider:model.providerId,modelId:model.model},signal)
   if(thinking&&thinking!=='auto')await command(id,{type:'set_thinking_level',level:thinking==='none'?'off':thinking},signal)
   const changed=await command(id,{type:'set_tools',...selection},signal)
   if(changed?.sessionId)id=changed.sessionId
  }else{
   const d=await call('/api/agent/new',{type:'ensure_session',cwd:dir,...(model?.providerId&&model.model?{provider:model.providerId,modelId:model.model}:{}),...(thinking&&thinking!=='auto'?{thinkingLevel:thinking==='none'?'off':thinking}:{}),...selection},'POST',signal)
   if(!d.sessionId)throw fail(502,'Pi 세션 ID 없음');id=d.sessionId
  }
  // Persist native session ID before admitting any billable prompt.
  await onSession(id)
  if(!toolsEnabled){const tools=await command(id,{type:'get_tools'},signal);if(!Array.isArray(tools)||tools.some(t=>t.active===true))throw fail(409,'도구가 비활성화된 Pi 세션을 확보하지 못했습니다.')}
  if(requiredTools.length){const tools=await command(id,{type:'get_tools'},signal);if(!Array.isArray(tools)||requiredTools.some(name=>!tools.some(t=>t.name===name&&t.active===true&&t.declarationHidden!==true)))throw fail(409,'필수 Pi 확장 도구가 활성화되지 않았습니다. 확장 설치 후 Pi Web을 재시작하세요.')}
  if(strictTools){const tools=await command(id,{type:'get_tools'},signal);if(!Array.isArray(tools)||tools.some(t=>t.active===true&&!(toolNames||[]).includes(t.name)))throw fail(409,'요청한 도구 범위를 벗어난 Pi 세션입니다.')}
  const start=Date.now()
  let accepted=false
  try{
   await command(id,{type:'prompt',message:prompt,...(images.length?{images}:{})},signal);accepted=true
   for(;;){
    if(signal?.aborted)throw signal.reason
    const state=await lease(id)
    await onPoll(state)
    if(state.awaitingInput)throw fail(409,'Pi 확장 입력이 필요합니다. 원본 세션에서 직접 실행하세요.')
    if(!state.running&&!state.subagentsActive)break
    if(Date.now()-start>30*60*1000)throw fail(408,'Pi 작업 실행 시간 초과')
    await delay(1000,undefined,{signal})
   }
   const d=await snapshot(id),messages=d.context?.messages
   if(!Array.isArray(messages))throw fail(502,'Pi 원본 기록 형식 오류')
   const user=messages.findLastIndex(m=>m.role==='user'&&(typeof m.content==='string'?m.content===prompt:Array.isArray(m.content)&&m.content.filter(b=>b.type==='text').map(b=>b.text).join('\n')===prompt))
   const turn=user<0?[]:messages.slice(user+1),last=turn.findLast(m=>m.role==='assistant')
   const evidence=nativeReceipts(turn,dir);if(turn.some(m=>m.role==='user'))evidence.complete=false
   if(user<0||!last||typeof d.stats?.userMessages==='number'&&d.stats.userMessages<=baselineUsers||['error','aborted'].includes(last.stopReason))throw fail(502,last?.errorMessage||'Pi 응답이 완료되지 않았습니다.')
   const text=Array.isArray(last.content)?last.content.filter(b=>b.type==='text').map(b=>b.text).join('\n'):String(last.content||'')
   const tokens=Math.max(0,Number(d.stats?.tokens?.total||0)-baseline)
   const calls=Math.max(0,Number(d.stats?.assistantMessages||0)-baselineReplies)
   return {sessionId:id,text,tokens,calls,evidence,estimatedCalls:calls,model:last.model,providerId:last.provider,stopReason:last.stopReason}
  }catch(error){
   // An interrupted HTTP admission is an unknown outcome, never a retry.
   if(accepted||signal?.aborted||!error.status)await abort(id).catch(()=>{})
   throw error
  }
 }
 return {call,command,cwd,catalog,run,abort,snapshot}
}
