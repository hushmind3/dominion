import {useState,useEffect} from 'react'
import {Button,SelectInput,TextArea} from '../../components/Primitives'
import {Notice,Panel,useRemote,refresh} from '../../components/UI'
import {post} from '../../api'
type Principle={id:string;principle:string;workspaceDir:string;supportingCases:string[];lastExperiment?:Result}
type Rule={id:string;principleId:string;agentId:string;status:string;uses:number;successes:number;failures:number}
type Result={independentUnits?:number;controlSuccess?:number;treatmentSuccess?:number;verdict?:string;pValue?:number;delta?:number}
type Experiment={id:string;principleId:string;agentId:string;status:string;caseCount:number;trialCount:number;result?:Result;error?:string;trials?:{caseId:string;arm:string;sessionId:string;status:string;passed?:boolean}[]}
type Data={principles:Principle[];rules:Rule[];experiments:Experiment[]}
type Agent={id:string;name:string;model?:string;providerId?:string}
const empty:Data={principles:[],rules:[],experiments:[]}
export function TransferControls(){
 const data=useRemote<Data>('/api/transfer',empty)
 const [selected,setSelected]=useState(''),[agent,setAgent]=useState(''),[cases,setCases]=useState(''),[busy,setBusy]=useState(false),[error,setError]=useState('')
 const principle=data.value.principles.find(p=>p.id===selected)
 const agents=useRemote<Agent[]>(selected?'/api/transfer/agents?principleId='+encodeURIComponent(selected):null,[])
 useEffect(()=>{const timer=setInterval(()=>{if(!document.hidden)void data.reload()},4000);return()=>clearInterval(timer)},[data.reload])
 const send=async(action:string,target=agent,principleId=selected)=>{
  if(busy)return;setBusy(true);setError('')
  try{
   if(action==='experiment'){
    const parsed=JSON.parse(cases)
    if(!Array.isArray(parsed)||parsed.length<10||parsed.length>16)throw Error('서로 다른 사례 10~16개를 입력하세요.')
    if(!confirm('실제 모델을 '+(parsed.length*2)+'회 새 세션으로 호출합니다. 사용료가 발생할 수 있습니다. 실행할까요?'))return
    await post('/api/transfer/experiments',{principleId,agentId:target,cases:parsed,confirm:true})
   }else if(action==='cancel'){await post('/api/jobs/'+encodeURIComponent(target)+'/cancel',{})}
   else await post('/api/transfer',{principleId,agentId:target,action})
   await data.reload();refresh('/api/synergy','/api/jobs')
  }catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 return <Panel className="space-y-3 p-4">
  <h3 className="font-semibold text-sm">전이 승인 및 대조 실험</h3>
  <Notice message={error||data.error||agents.error}/>
  <p className="text-xs text-muted">실제 복구 기록에서 추출된 원리만 선택합니다. 같은 작업 폴더와 검증 유형에 승인된 참고 지침을 적용하며, 도구 권한은 변경하지 않습니다.</p>
  <SelectInput aria-label="전이 원리" value={selected} onChange={e=>{setSelected(e.target.value);setAgent('')}}><option value="">원리 선택</option>{data.value.principles.map(p=><option key={p.id} value={p.id}>{p.principle} · {p.supportingCases.length}건</option>)}</SelectInput>
  {principle&&<><p className="break-all text-xs">{principle.workspaceDir}</p><SelectInput aria-label="대상 에이전트" value={agent} onChange={e=>setAgent(e.target.value)}><option value="">대상 에이전트</option>{agents.value.map(a=><option key={a.id} value={a.id}>{a.name} · {a.model||'기본 모델'}</option>)}</SelectInput><Button size="sm" disabled={busy||!agent} onClick={()=>void send('approve')}>전이 승인</Button><details className="rounded border border-divider p-2"><summary className="cursor-pointer text-sm">대조 실험 등록</summary><p className="my-2 text-xs text-muted">동일 모델의 새 세션에서 원리 미적용·적용 답변을 비교합니다. 정답과 정확히 일치하는지 검사하며, 실제 파일 변경 효과나 일반 성능 향상을 보장하지 않습니다. 정답은 모델에 보내지 않습니다.</p><TextArea aria-label="실험 사례 JSON" rows={6} value={cases} onChange={e=>setCases(e.target.value)} placeholder={'[{"prompt":"평가할 지시","expected":"기대하는 정확한 답변"}, ...]'} /><Button size="sm" disabled={busy||!agent||!cases.trim()} onClick={()=>void send('experiment')}>실험 등록</Button></details></>}
  {data.value.rules.map(r=><div key={r.id} className="rounded border border-divider p-2 text-xs"><strong>{r.agentId} · {r.status}</strong><p>적용 {r.uses} · 조건 충족 {r.successes} · 미충족 {r.failures}</p>{r.status==='active'&&<Button size="sm" variant="ghost" disabled={busy} onClick={()=>void send('revoke',r.agentId,r.principleId)}>전이 철회</Button>}</div>)}
  {data.value.experiments?.map(e=><details key={e.id} className="rounded border border-divider p-2 text-xs"><summary>{e.agentId} · {e.status} · {e.trialCount}/{e.caseCount*2} 세션</summary>{e.result?.verdict&&<p>대조군 {e.result.controlSuccess}/{e.result.independentUnits} · 적용군 {e.result.treatmentSuccess}/{e.result.independentUnits} · {e.result.verdict} · p={e.result.pValue?.toFixed(4)}</p>}{e.error&&<p className="text-rose-600">{e.error}</p>}{['queued','running'].includes(e.status)&&<Button size="sm" disabled={busy} onClick={()=>void send('cancel',e.id)}>실험 중단</Button>}{e.trials?.map(t=><p key={t.sessionId}><a className="underline" href={'#/chat?session='+encodeURIComponent(t.sessionId)}>{t.arm} · {t.status} · {t.passed===undefined?'미평가':t.passed?'일치':'불일치'}</a></p>)}</details>)}
 </Panel>
}
