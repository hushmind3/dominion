import {NativeSessionUsage} from './NativeFineSettings'
import {useCallback,useEffect,useState} from 'react'
import {Button,SelectInput} from '../components/Primitives'
import {piInvoke,onNative,draftMode,setDraftMode,isolatedDraft,setIsolatedDraft} from '../pi-desktop'

const errorText=(e:unknown)=>e instanceof Error?e.message:String(e)
const stateLabel=(s:string)=>({running:'실행 중',queued:'대기',completed:'완료',finished:'완료',failed:'실패',waiting:'대기',waiting_permission:'승인 대기',paused:'일시정지',budget_exhausted:'예산 소진',stopped:'중지',idle:'대기',interrupted:'중단',cancelled:'취소'} as Record<string,string>)[s]||s
export function NativeSessionControls({id,input,onInput,onSession,active}:{id?:string;input:string;onInput:(s:string)=>void;onSession:(s:string)=>void;active:boolean}){
 const [state,setState]=useState<any>({}),[error,setError]=useState(''),[pending,setPending]=useState(false),[draft,setDraft]=useState(draftMode),[isolated,setIsolated]=useState(isolatedDraft)
 const [availableModes,setAvailableModes]=useState<any[]>([])
 useEffect(()=>{void piInvoke('modesCatalog').then(r=>setAvailableModes(r.modes||[])).catch(e=>setError(errorText(e)))},[])
 const [mode,setMode]=useState('agent'),[preview,setPreview]=useState<any>(null),[show,setShow]=useState(false)
 const remote=id?.startsWith('remote:')||false;
 const [remotePending,setRemotePending]=useState<any>({permissions:[],asks:[]});
 useEffect(()=>{if(!remote)return;return onNative('remoteInteractions',e=>{if(e.sessionId!==id)return;if(e.kind==='snapshot')setRemotePending({permissions:e.permissions||[],asks:e.asks||[]});else if(e.kind==='resolved')setRemotePending((old:any)=>({permissions:old.permissions.filter((q:any)=>q.requestId!==e.requestId),asks:old.asks.filter((q:any)=>q.requestId!==e.requestId)}))})},[id,remote]);
 const reload=useCallback(async()=>{
  if(!id||!active)return
  try{
   const [session,status,queue,interactive,plans,run]=await Promise.all([
    piInvoke('sessionGet',{id,messageLimit:1,contentLimit:1}),piInvoke('agentGetStatus',id),piInvoke('agentQueueList',{sessionId:id}),remote?Promise.resolve(null):piInvoke('pendingInteractive',{sessionId:id}),piInvoke('plansPending',{sessionId:id}),remote?Promise.resolve({run:null}):piInvoke('modesRunGet',id)
   ])
   setState({session:session.session,status:status.status,queue:queue.entries||[],interactive,plans:plans.plans||[],run:run.run})
   setMode(session.session?.mode||'agent')
  }catch(e){setError(errorText(e))}
 },[id,active,remote])
 useEffect(()=>{setState({});setPreview(null);void reload();if(!id||!active)return
  let timer:ReturnType<typeof setTimeout>|undefined
  const refresh=(event:any)=>{if(event?.sessionId&&event.sessionId!==id)return;if(timer)clearTimeout(timer);timer=setTimeout(()=>void reload(),180)}
  const off=['sessionsChanged','agentQueueChanged','plansChanged','modesChanged'].map(k=>onNative(k,refresh))
  off.push(onNative('agentMessage',v=>{if(v?.sessionId===id&&['agent_start','agent_end','error','status','asktool_request','tool_permission_request','planning_state'].includes(v.event?.type))refresh(v)}))
  const poll=setInterval(()=>void reload(),4000)
  return()=>{off.forEach(f=>f());clearInterval(poll);if(timer)clearTimeout(timer)}
 },[id,active,reload])
 const act=async(fn:()=>Promise<unknown>)=>{setPending(true);setError('');try{await fn();await reload()}catch(e){setError(errorText(e))}finally{setPending(false)}}
 const running=Boolean(state.status?.isRunning),run=state.run
 const currentMode=id?mode:draft
 const chooseMode=(value:string)=>{if(!id){setDraft(value);setDraftMode(value);return}void act(async()=>{await piInvoke('sessionConfigure',id,{mode:value});setMode(value)})}
 return <div className="space-y-2 px-2 py-1 text-xs">
 <div className="flex flex-wrap items-center gap-2">
 <label className="flex items-center gap-1">실행 모드 <SelectInput className="!w-auto !py-1" value={currentMode} disabled={running||pending} onChange={e=>chooseMode(e.target.value)}><option value="agent">Agent</option><option value="plan">Plan · 계획</option><option value="goal">Goal · 목표</option>{!remote&&availableModes.filter(m=>!['agent','plan','goal'].includes(m.id)).map(m=><option key={m.id} value={m.id}>{m.label||m.id}</option>)}{!['agent','plan','goal'].includes(currentMode)&&!availableModes.some(m=>m.id===currentMode)&&<option value={currentMode}>{currentMode}</option>}</SelectInput></label>
 {!id&&<label className="flex items-center gap-1"><input type="checkbox" checked={isolated} onChange={e=>{setIsolated(e.target.checked);setIsolatedDraft(e.target.checked)}}/> Git 작업트리 격리</label>}
 {id&&<Button size="sm" variant="ghost" onClick={()=>{setShow(!show);void reload()}}>실행 제어 {running?'· 실행 중':''}{state.queue?.length?' · 대기 '+state.queue.length:''}</Button>}
 </div>
 {id&&running&&<div className="flex flex-wrap gap-2"><Button size="sm" disabled={!input.trim()||pending} onClick={()=>void act(async()=>{await piInvoke('agentQueuePush',{sessionId:id,content:input});onInput('')})}>다음 작업 예약</Button><Button size="sm" disabled={remote||!input.trim()||!state.status?.currentTurnId||pending} onClick={()=>void act(async()=>{await piInvoke('agentSteer',{sessionId:id,content:input,expectedTurnId:state.status.currentTurnId});onInput('')})}>실행 중 추가 지시</Button><Button size="sm" disabled={pending} onClick={()=>void act(()=>piInvoke('agentStop',{sessionId:id,turnId:state.status?.currentTurnId}))}>현재 턴 종료</Button><Button size="sm" variant="danger" disabled={pending} onClick={()=>void act(()=>piInvoke('agentAbort',{sessionId:id,turnId:state.status?.currentTurnId}))}>즉시 중단</Button>{!remote&&<Button size="sm" disabled={pending} onClick={()=>void act(()=>piInvoke('agentStopSubagents',{sessionId:id}))}>하위 에이전트 중지</Button>}</div>}
 {remote&&remotePending.permissions?.map((q:any)=><div key={q.requestId} className="border rounded-lg border-divider p-2"><strong>원격 승인: {q.toolName}</strong><pre className="whitespace-pre-wrap">{JSON.stringify(q.argsPreview,null,2)}</pre><Button size="sm" disabled={pending} onClick={()=>void act(()=>piInvoke('toolResolvePermission',{requestId:q.requestId,decision:'allow-once'}))}>1회 허용</Button><Button size="sm" disabled={pending} onClick={()=>void act(()=>piInvoke('toolResolvePermission',{requestId:q.requestId,decision:'deny'}))}>거절</Button></div>)}
 {id&&(remote?remotePending:state.interactive)?.asks?.map((ask:any)=><AskCard key={ask.requestId} ask={ask} busy={pending} submit={answers=>void act(()=>piInvoke('askToolResolve',{requestId:ask.requestId,sessionId:id,answers}))}/>)}
 {id&&state.plans?.filter((p:any)=>p.status==='pending').map((p:any)=><div className="rounded-xl border border-divider bg-surface-soft p-3" key={p.id}><strong>{p.kind==='goal'?'목표 승인':'계획 승인'} · {p.title}</strong><pre className="max-h-48 overflow-auto whitespace-pre-wrap mt-2">{p.markdown}</pre><p className="my-2">{p.question}</p><div className="flex gap-2">{(['approve','reject'] as const).map(action=><Button key={action} size="sm" variant={action==='approve'?'primary':'secondary'} disabled={pending} onClick={()=>void act(async()=>{await piInvoke('plansResolve',{proposalId:p.id,sessionId:id,turnId:p.turnId,toolCallId:p.toolCallId,version:p.version,action,...(action==='approve'?{targetPermissionMode:'ask'}:{})})})}>{action==='approve'?'승인하고 실행':'거절'}</Button>)}</div></div>)}
 {id&&show&&<div className="max-h-64 space-y-2 overflow-auto rounded-xl border border-divider p-3">
 <div>상태: {running?'실행 중':'대기'} {state.status?.activity?.phase&&' · '+state.status.activity.phase}</div>
 {state.queue?.map((q:any)=><div key={q.id} className="flex flex-wrap items-center gap-1 border-t border-divider py-1"><span className="flex-1 truncate">{q.content}</span>{!remote&&<Button size="sm" disabled={pending} onClick={()=>void act(()=>piInvoke('agentQueuePrioritize',{turnId:q.id}))}>우선</Button>}<Button size="sm" disabled={pending} onClick={()=>void act(()=>piInvoke('agentQueueRemove',{turnId:q.id,...(remote?{sessionId:id}:{})}))}>삭제</Button></div>)}
 {run&&<div className="space-y-1"><strong>목표/모드 실행 · {stateLabel(run.state)}</strong><p>단계 {run.stageId} · {run.roundsCompleted}회 · {run.tokensUsed?.toLocaleString()} 토큰</p>{run.lastError&&<p>{run.lastError}</p>}{run.completionReport&&<pre className="whitespace-pre-wrap">{JSON.stringify(run.completionReport,null,2)}</pre>}<div className="flex gap-1">{(['pause','resume','stop'] as const).map(action=><Button key={action} size="sm" disabled={pending} onClick={()=>void act(()=>piInvoke('modesRunControl',{sessionId:id,runId:run.id,expectedRevision:run.revision,action}))}>{({pause:'일시정지',resume:'재개',stop:'중지'})[action]}</Button>)}</div></div>}
 {state.session?.worktree&&<div className="space-y-1"><strong>작업트리 · {state.session.worktree.branch}</strong><div className="flex flex-wrap gap-1"><Button size="sm" disabled={pending||running} onClick={()=>void act(()=>piInvoke('worktreeSync',{sessionId:id}))}>원본 동기화</Button><Button size="sm" disabled={pending||running} onClick={()=>void act(async()=>setPreview(await piInvoke('worktreePreview',{sessionId:id})))}>병합 미리보기</Button><Button size="sm" onClick={()=>void act(()=>piInvoke('worktreeReveal',{sessionId:id}))}>폴더 열기</Button></div>{preview&&<div><pre className="max-h-32 overflow-auto whitespace-pre-wrap">{JSON.stringify({branch:preview.branch,ownerBranch:preview.ownerBranch,files:preview.files,commits:preview.commits,conflict:preview.conflict},null,2)}</pre><Button size="sm" disabled={pending||preview.conflict||running} onClick={()=>{if(confirm('미리보기의 변경 사항을 원본 브랜치에 병합하시겠습니까?'))void act(async()=>{await piInvoke('worktreeMerge',{sessionId:id,previewToken:preview.previewToken});setPreview(null)})}}>병합 확정</Button></div>}</div>}
 <Button size="sm" disabled={running||pending} onClick={()=>void act(()=>piInvoke('agentCompact',{sessionId:id}))}>컨텍스트 압축 요청</Button>
 <Button size="sm" onClick={()=>void act(async()=>{const r=await piInvoke('sessionFork',{sessionId:id});if(r.session?.id)onSession(r.session.id)})}>세션 분기</Button>
 </div>}
 {id&&!remote&&<NativeSessionUsage id={id}/>}
 {error&&<p role="alert" className="text-rose-700 break-words">{error}</p>}
 </div>
}
function AskCard({ask,busy,submit}:{ask:any;busy:boolean;submit:(a:Array<string[]|null>)=>void}){
 const [answers,setAnswers]=useState<Record<number,string[]>>({})
 return <div className="rounded-xl border border-divider bg-surface-soft p-3 space-y-2"><strong>에이전트 질문</strong>{ask.questions.map((q:any,i:number)=><div key={i}><p>{q.question}</p>{q.options.map((o:any,j:number)=>{const value=typeof o==='string'?o:o.label;const checked=(answers[i]||[]).includes(value);return <label className="flex gap-2 py-1" key={j}><input type={q.multiSelect?'checkbox':'radio'} name={ask.requestId+'-'+i} checked={checked} onChange={()=>setAnswers(old=>({...old,[i]:q.multiSelect?(checked?(old[i]||[]).filter(v=>v!==value):[...(old[i]||[]),value]):[value]}))}/>{value}{o.description&&' · '+o.description}</label>})}</div>)}<Button size="sm" disabled={busy} onClick={()=>submit(ask.questions.map((_:unknown,i:number)=>answers[i]||null))}>응답 제출</Button></div>
}
export function NativeToolRow({message}:{message:any}){
 const t=message.metadata?.nativeTool
 if(!t)return null
 return <details className="rounded-xl border border-divider bg-surface-soft px-3 py-2 text-xs"><summary className="cursor-pointer">{message.metadata?.agentName&&message.metadata.agentName+' · '}{t.name} · {stateLabel(t.status||'')}</summary><pre className="max-h-64 overflow-auto whitespace-pre-wrap break-words">{JSON.stringify({args:t.args,result:t.result,durationMs:t.duration},null,2)}</pre></details>
}
