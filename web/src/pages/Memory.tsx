import {PiContextPanel} from '../features/PiContextPanel'
import {piWebEnabled} from '../pi-web'
import {useEffect,useState} from 'react'
import {BookOpenText, Check, Pencil, Plus, Trash2, X} from 'lucide-react'
import {del, post, type Agent} from '../api'
import {Button, TextInput, TextArea, SelectInput} from '../components/Primitives'
import {Action, FormField, Headline, Notice, Panel, Subheading, useRemote} from '../components/UI'
import {LearningRecords} from './memory/LearningRecords'
import {t,useLocale,type LocaleKey} from '../i18n'
import {GrowthDashboard} from './memory/Growth'
import {HarnessPromptsPanel} from './memory/HarnessPromptsPanel'
import {SystemPromptPanel} from './memory/SystemPromptPanel'
import {SourceEvidence} from './memory/SourceEvidence'

type Memory={
 id:string;text:string;scope?:string;agentId?:string;sessionId?:string;partitionKey?:string;
 status?:string;retrievalEligible:boolean;source?:string;createdAt?:string;lastUsedAt?:string;
 importance?:number;verification?:string;sourceMessageIds?:string[];evidenceQuote?:string;
 forgetReason?:string;archiveReason?:string;expiresAt?:string;validFrom?:string;validUntil?:string;supersededBy?:string;supersededAt?:string;changeSourceMessageIds?:string[];changeEvidenceQuote?:string;changeKind?:string;
}
type MemoryTransition={id:string;fromMemoryId:string;toMemoryId:string;occurredAt:string;kind:string;sourceMessageIds:string[];evidenceQuote:string;before:Memory;after:Memory}
const statusLabels:Record<string,LocaleKey>={active:'memory.status.active',archived:'memory.status.archived',superseded:'memory.status.superseded',deleted:'memory.status.deleted',draft:'memory.status.draft',excluded:'memory.status.excluded'}
const sourceLabels:Record<string,LocaleKey>={user:'memory.source.user',learn:'memory.source.learn',agent:'memory.source.agent',reflect:'memory.source.reflect',compression:'memory.source.compression'}
const displayTime=(time?:string)=>time&&Number.isFinite(Date.parse(time))?new Date(time).toLocaleString():t('memory.time.none')
const statusOf=(memory:Memory)=>memory.retrievalEligible?'active':memory.status&&memory.status!=='active'?memory.status:'excluded'

export function MemoryPage(){
 const en=useLocale()==='en'
 const readTab=(): 'memories'|'harness'|'systemPrompt'=>{
  const view=new URLSearchParams(window.location.hash.split('?')[1]||'').get('view')
  return view==='harness'?'harness':view==='systemPrompt'?'systemPrompt':'memories'
 }
 const [tab,setTab]=useState<'memories'|'harness'|'systemPrompt'>(readTab)
 useEffect(()=>{
  const sync=()=>setTab(readTab())
  window.addEventListener('hashchange',sync)
  return()=>window.removeEventListener('hashchange',sync)
 },[])
 const chooseTab=(next:'memories'|'harness'|'systemPrompt')=>{
  setTab(next)
  window.location.hash=next==='memories'?'#/memory':'#/memory?view='+next
 }
 const memories=useRemote<Memory[]>('/api/memories',[])
 const agents=useRemote<Agent[]>('/api/agents',[])
 const [query,setQuery]=useState(''),[text,setText]=useState(''),[scope,setScope]=useState('shared')
 const [status,setStatus]=useState('active'),[owner,setOwner]=useState('all')
 const [error,setError]=useState(''),[notice,setNotice]=useState(''),[busy,setBusy]=useState(false)
 const [extensionState,setExtensionState]=useState<{installed:boolean;conflict:boolean;upgradable?:boolean}>();
 const [extensionBusy,setExtensionBusy]=useState(false);
 const readExtension=async()=>{const r=await fetch('/product-api/memory/extension');const data=await r.json();if(!r.ok)throw Error(data.error);setExtensionState(data)};
 useEffect(()=>{if(piWebEnabled)void readExtension().catch(e=>setError(e.message))},[]);
 const activateExtension=async()=>{if(extensionBusy||!confirm('Pi 기억 확장으로 관련 기억 자동 참조·수동 검색 도구를 활성화합니다. 기존 설정과 사용자 파일은 보존하며, 새 세션 또는 /reload 후 적용됩니다. 진행할까요?'))return;setExtensionBusy(true);setError('');try{const r=await fetch('/product-api/memory/extension',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({confirm:true})});const data=await r.json();if(!r.ok)throw Error(data.error);setExtensionState(data)}catch(e){setError((e as Error).message)}finally{setExtensionBusy(false)}};
 const algorithms=useRemote<{id:string;kind:string;implementation:string;status:string}[]>(piWebEnabled?'/api/algorithms':null,[])
 const maintain=async()=>{setBusy(true);setError('');try{const preview=await post<{duplicates:unknown[];compression:unknown[];forgetCandidates:unknown[]}>('/api/memory/maintenance',{});if(confirm('중복 '+preview.duplicates.length+'개, 요약 '+preview.compression.length+'개. 원본을 보존하고 적용할까요?')){await post('/api/memory/maintenance',{confirm:true});await memories.reload();setNotice('기억 정리 적용 완료')}}catch(e){setError((e as Error).message)}finally{setBusy(false)}}
 const chooseAlgorithm=async(id:string)=>{if(!confirm('평가되지 않은 제품 알고리즘을 명시적으로 활성화할까요?'))return;try{await post('/api/algorithms/'+encodeURIComponent(id)+'/activate',{force:true});await algorithms.reload()}catch(e){setError((e as Error).message)}}
 const [showRecords,setShowRecords]=useState(false)
 const [editingId,setEditingId]=useState(''),[editText,setEditText]=useState('')
 const [visibleLimit,setVisibleLimit]=useState(40)
 useEffect(()=>setVisibleLimit(40),[query,status,owner])
 const agentNames=new Map(agents.value.map(agent=>[agent.id,agent.name]))
 const sessionScoped=(m:Memory)=>m.scope==='session'||(m.scope!=='global'&&!m.partitionKey&&['learn','agent'].includes(m.source??''))
 const agentOf=(m:Memory)=>{
  if(!sessionScoped(m)&&(!m.scope||['shared','global'].includes(m.scope)))return undefined
  return m.agentId??(!['shared','global','session','agent'].includes(m.scope??'shared')?m.scope:undefined)
 }
 const ownerName=(m:Memory)=>{
  const agent=agentOf(m)
  if(sessionScoped(m))return agent?t('memory.scopeLabel.session')+' · '+(agentNames.get(agent)??agent):t('memory.scopeLabel.session')
  if(m.scope==='global')return t('memory.scopeLabel.workspace')
  if(!m.scope||m.scope==='shared')return t('memory.scopeLabel.shared')
  return agent?agentNames.get(agent)??agent:t('memory.scopeLabel.unknown')
 }
 const owners=[...new Set(memories.value.map(agentOf).filter((id):id is string=>!!id))]
 const filtered=memories.value.filter(m=>{
  const agent=agentOf(m)
  const matchesScope=owner==='all'||(owner==='session'?sessionScoped(m):owner==='shared'?!sessionScoped(m)&&(!m.scope||['shared','global'].includes(m.scope)):owner===agent)
  return (status==='all'||statusOf(m)===status)&&matchesScope
   &&[m.text,ownerName(m),m.source].join(' ').toLowerCase().includes(query.trim().toLowerCase())
 })
 const save=async()=>{
  if(!text.trim()||busy)return
  setBusy(true);setError('');setNotice('')
  try{
   await post('/api/memories',{text:text.trim(),status:'active',source:'user',...(scope==='shared'?{scope}:{scope:'agent',agentId:scope})})
   setText('');setNotice(t('memory.saved'));setStatus('active');setOwner('all');await memories.reload()
  }catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 const beginEdit=(memory:Memory)=>{
  setEditingId(memory.id);setEditText(memory.text);setError('');setNotice('')
 }
 const saveEdit=async()=>{
  if(busy||!editingId||!editText.trim())return
  setBusy(true);setError('');setNotice('')
  try{
   await post('/api/memory/revise/'+encodeURIComponent(editingId),{text:editText.trim()})
   setEditingId('');setEditText('');setNotice(en?'Memory corrected':'기억을 수정하고 변경 이력을 보존했습니다.')
   await memories.reload()
  }catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 const drop=async(id:string)=>{
  if(busy||!confirm(t('memory.delete')+'?'))return
  setBusy(true);setError('');setNotice('')
  try{await del('/api/memories/'+encodeURIComponent(id));await memories.reload()}catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 return <div className="mx-auto w-full max-w-[1320px] px-5 py-4 sm:px-7 lg:px-6 lg:pb-8">
  <Headline eyebrow={t('ui.eyebrow.memory')} title={tab==='memories'?t('memory.title'):'지침 관리'}
   description={tab==='harness'?'실제 모델 실행 단계에서 사용하는 지침 템플릿을 확인하고 수정합니다.':tab==='systemPrompt'?'공통 지침과 에이전트 페르소나, 실제 시스템 프롬프트를 미리 보고 수정합니다.':t('memory.description')}/>

  <div role="tablist" aria-label="기억·하네스 지침" className="mb-5 flex flex-wrap gap-2 border-b border-divider pb-3">
   {([['memories','기억'],['systemPrompt','프롬프트'],['harness','실행 지침']] as const).map(([key,label])=>
    <button key={key} type="button" role="tab" aria-selected={tab===key} onClick={()=>chooseTab(key)}
     className={'rounded-lg px-4 py-2 text-[13px] font-semibold '+(tab===key?'bg-ink-strong text-white':'bg-[#F4F1EB] text-[#776E64]')}>{label}</button>)}
  </div>
  {tab==='harness'||tab==='systemPrompt'?piWebEnabled?<PiContextPanel/>:tab==='harness'?<HarnessPromptsPanel/>:<SystemPromptPanel/>:<>
  <Notice message={error||memories.error||agents.error}/>
  {piWebEnabled&&<Panel className="mb-4 p-4 space-y-2"><strong>Pi 기억 도구</strong><p className="text-xs text-muted">{extensionState?.installed?'Pi 기억 확장 파일 설치됨 · 순정 Pi 코딩 세션에서 관련 기억을 참고 메시지로 전달하고 검색 도구도 제공합니다. Pi Web 일반 대화(Chat only)는 원본 특성상 확장을 로딩하지 않습니다. 새 코딩 세션 또는 /reload에서 실제 동작을 확인하세요.':extensionState?.conflict?'기존 확장과 충돌합니다. 사용자 수정 파일을 보호했으므로 수동 확인이 필요합니다.':extensionState?.upgradable?'기존 Pi 기억 확장을 보존된 파일 검증 후 업데이트할 수 있습니다. 새 세션 또는 /reload 후 적용됩니다.':'수동 기억 저장은 이미 동작합니다. 관련 기억을 후속 모델 요청에 전달하려면 Pi 기억 확장을 사용자 선택으로 설치하세요.'}</p>{extensionState&&!extensionState.installed&&!extensionState.conflict&&<Button disabled={extensionBusy} onClick={()=>void activateExtension()}>{extensionState.upgradable?'Pi 기억 확장 업데이트':'Pi 기억 확장 설치'}</Button>}</Panel>}
  {piWebEnabled&&<Panel className="mb-4 p-4 space-y-2"><strong>기억 알고리즘</strong><div className="grid gap-2">{[...new Set(algorithms.value.map(a=>a.kind))].map(kind=><label key={kind} className="flex items-center justify-between gap-2 text-xs">{kind}<select value={algorithms.value.find(a=>a.kind===kind&&a.status==='active')?.id||''} onChange={event=>void chooseAlgorithm(event.target.value)}>{algorithms.value.filter(a=>a.kind===kind).map(a=><option key={a.id} value={a.id}>{a.implementation}</option>)}</select></label>)}</div><Button disabled={busy} onClick={()=>void maintain()}>기억 정리 미리보기</Button></Panel>}
  {notice&&<div role="status" className="my-3 flex items-center gap-2 rounded-xl border border-emerald-200 bg-emerald-50 p-3 text-sm text-emerald-700"><Check size={16}/>{notice}</div>}
  <div className="grid grid-cols-1 items-start gap-5 xl:grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)]">
   <Panel className="min-w-0 p-5">
    <Subheading title={t('memory.new')} extra={<Action disabled={busy||!text.trim()} onClick={save}><Plus size={16}/> {t('memory.save')}</Action>}/>
    <FormField label={t('memory.content')}><TextArea rows={6} maxLength={2000} value={text} onChange={e=>setText(e.target.value)}/></FormField>
    <FormField label={t('memory.scope')}><SelectInput value={scope} onChange={e=>setScope(e.target.value)}><option value="shared">{t('memory.scope.shared')}</option>{agents.value.map(a=><option key={a.id} value={a.id}>{a.name}</option>)}</SelectInput></FormField>
    <p className="mt-4 text-sm text-muted">{t('memory.note')}</p>
   </Panel>
   <div>
    <Subheading title={memories.loading?t('memory.loading'):memories.error?t('memory.unavailable'):t('memory.count',{count:filtered.length})}/>
    <div className="mb-4 grid gap-2 sm:grid-cols-2">
     <TextInput className="sm:col-span-2" aria-label={t('memory.searchAria')} value={query} onChange={e=>setQuery(e.target.value)} placeholder={t('memory.search')}/>
     <SelectInput aria-label={t('memory.statusAria')} value={status} onChange={e=>setStatus(e.target.value)}><option value="all">{t('memory.status.all')}</option>{Object.entries(statusLabels).map(([key,label])=><option key={key} value={key}>{t(label)}</option>)}</SelectInput>
     <SelectInput aria-label={t('memory.scopeAria')} value={owner} onChange={e=>setOwner(e.target.value)}><option value="all">{t('memory.owner.all')}</option><option value="shared">{t('memory.owner.shared')}</option><option value="session">{t('memory.owner.session')}</option>{owners.map(id=><option key={id} value={id}>{agentNames.get(id)??id}</option>)}</SelectInput>
    </div>
    <div className="flex flex-col gap-3">{filtered.slice(0,visibleLimit).map(m=><Panel key={m.id} className="min-w-0 p-4">
     <div className="mb-2 flex flex-wrap items-center gap-2"><BookOpenText size={18}/><strong>{ownerName(m)}</strong><span className="text-xs text-muted">{t(statusLabels[statusOf(m)] ?? 'memory.status.excluded')}</span>
     {m.retrievalEligible&&<Button size="icon" variant="ghost" className="ml-auto" disabled={busy} onClick={()=>beginEdit(m)} aria-label={en?'Correct memory':'기억 수정'}><Pencil size={16}/></Button>}
     <Button size="icon" variant="ghost" className={m.retrievalEligible?'':'ml-auto'} disabled={busy} onClick={()=>void drop(m.id)} aria-label={t('memory.delete')}><Trash2 size={16}/></Button></div>
     {editingId===m.id?<div className="grid gap-2">
      <TextArea rows={4} maxLength={2000} aria-label={en?'Correct memory content':'기억 내용 수정'} value={editText} onChange={event=>setEditText(event.target.value)}/>
      <div className="flex flex-wrap gap-2">
       <Button size="sm" disabled={busy||!editText.trim()||editText.trim()===m.text} onClick={()=>void saveEdit()}><Check size={14}/>{en?'Save correction':'수정 저장'}</Button>
       <Button size="sm" variant="ghost" disabled={busy} onClick={()=>{setEditingId('');setEditText('')}}><X size={14}/>{en?'Cancel':'취소'}</Button>
      </div>
     </div>:<p className="whitespace-pre-wrap">{m.text}</p>}
     <div className="mt-2 flex flex-wrap gap-x-3 text-xs text-muted"><span>{t('memory.source')} {sourceLabels[m.source??'user']?t(sourceLabels[m.source??'user'] as LocaleKey):m.source}</span><span>{t('memory.importance')} {typeof m.importance==='number'?m.importance.toFixed(2):t('memory.time.none')}</span><span>{t('memory.lastUsed')} {displayTime(m.lastUsedAt)}</span></div>
     <details className="mt-2 text-xs text-[#5C544A]"><summary className="cursor-pointer">{t('memory.evidence')}</summary><div className="mt-2 grid gap-1 break-all"><span>{t('memory.created')} {displayTime(m.createdAt)}</span>{m.validFrom&&<span>{t('memory.validFrom')} {displayTime(m.validFrom)}</span>}{m.validUntil&&<span>{t('memory.validUntil')} {displayTime(m.validUntil)}</span>}{m.supersededAt&&<span>{t('memory.supersededAt')} {displayTime(m.supersededAt)}</span>}{m.supersededBy&&<span>{t('memory.supersededBy')} <code>{m.supersededBy}</code></span>}{m.changeKind&&<span>{t('memory.changeKind')} {m.changeKind}</span>}<span>{t('memory.verification')} {m.verification==='source_quote'?t('memory.verification.sourceQuote'):m.verification||t('memory.time.none')}</span>{m.partitionKey&&<span>{t('memory.workspace')} {m.partitionKey}</span>}{m.sessionId&&<span>{t('memory.sessionId')} {m.sessionId}</span>}{m.sourceMessageIds?.length?<span>{t('memory.sourceMessages')} {m.sourceMessageIds.map(id=><a key={id} className="underline" href={`${piWebEnabled?'/product-api':'/api'}/memory/source/${encodeURIComponent(id)}`} target="_blank" rel="noreferrer">{id} </a>)}</span>:null}{m.evidenceQuote&&<blockquote>{m.evidenceQuote}</blockquote>}{m.changeSourceMessageIds&&m.changeSourceMessageIds.length>0&&<><span>{t('memory.changeSource')}</span><SourceEvidence ids={m.changeSourceMessageIds}/></>}{m.changeEvidenceQuote&&<blockquote>{m.changeEvidenceQuote}</blockquote>}{m.archiveReason||m.forgetReason?<span>{t('memory.archiveReason')} {m.archiveReason??m.forgetReason}</span>:null}{m.expiresAt&&<span>{t('memory.expires')} {displayTime(m.expiresAt)}</span>}</div></details>
     <MemoryTransitionHistory id={m.id}/>
    </Panel>)}</div>
    {filtered.length>visibleLimit&&<Button variant="secondary" className="w-full" onClick={()=>setVisibleLimit(value=>value+40)}>{t('memory.showMore',{count:filtered.length-visibleLimit})}</Button>}
    {!filtered.length&&<Panel className="p-6 text-center text-sm text-muted">{memories.loading?t('memory.loading'):memories.error?t('memory.unavailable'):t('memory.empty')}</Panel>}
   </div>
  </div>
  <><details className="mt-6 rounded-xl border border-divider bg-surface p-4" onToggle={event=>setShowRecords(event.currentTarget.open)}>
   <summary className="cursor-pointer font-semibold">{t('memory.records')}</summary>
   {showRecords&&<LearningRecords/>}
  </details>
  <details className="mt-3 rounded-xl border border-divider bg-surface p-4">
   <summary className="cursor-pointer font-semibold">{t('memory.growth')}</summary>
   <GrowthDashboard/>
  </details></>
  </>}
 </div>
}

function MemoryTransitionHistory({id}:{id:string}){
 const locale=useLocale(),[open,setOpen]=useState(false)
 return <section className="mt-2 border-t border-divider pt-2"><button type="button" aria-expanded={open} className="text-left font-semibold" onClick={()=>setOpen(value=>!value)}>{locale==='en'?'Revision history':'변경 이력'}</button>{open&&<MemoryTransitionEvents id={id} locale={locale}/>}</section>
}
function MemoryTransitionEvents({id,locale}:{id:string;locale:string}){
 const history=useRemote<{events:MemoryTransition[]}>(`/api/memory/transitions/${encodeURIComponent(id)}`,{events:[]},false)
 if(history.loading&&!history.value.events.length)return <span>{locale==='en'?'Loading revision history…':'변경 이력 불러오는 중…'}</span>
 if(!history.value.events.length)return null
 return <div className="mt-2 grid gap-2">{history.value.events.map(event=><article key={event.id} className="grid gap-1 rounded-lg bg-[#F7F1E6] p-2 text-xs"><span>{displayTime(event.occurredAt)} · {event.kind}</span><span>{locale==='en'?'Before':'이전'}: {event.before?.text}</span><span>{locale==='en'?'After':'변경 후'}: {event.after?.text}</span>{event.evidenceQuote&&<blockquote>{event.evidenceQuote}</blockquote>}{event.sourceMessageIds?.length>0&&<SourceEvidence ids={event.sourceMessageIds}/>}</article>)}</div>
}


