import {useEffect,useState} from 'react'
import {BookOpenText,Check,FileText,Pencil,Plus,SlidersHorizontal,Trash2,UsersRound} from 'lucide-react'
import {ViewTabs} from '../components/ui/WorkspaceUI'
import {workspaceView} from '../utils/workspaceRouting'
import {PromptsPage} from './Prompts'
import {del,post,type Agent} from '../api'
import {Button,TextInput,TextArea,SelectInput} from '../components/Primitives'
import {Action,FormField,Headline,Notice,Panel,Subheading,useRemote} from '../components/UI'
import {LearningRecords} from './memory/LearningRecords'
import {t,useLocale,type LocaleKey} from '../i18n'
import {GrowthDashboard} from './memory/Growth'
import {HarnessPromptsPanel} from './memory/HarnessPromptsPanel'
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

function MemoryRecordsPage(){
 useLocale()
 const memories=useRemote<Memory[]>('/api/memories',[])
 const agents=useRemote<Agent[]>('/api/agents',[])
 const [query,setQuery]=useState(''),[text,setText]=useState(''),[scope,setScope]=useState('shared')
 const [status,setStatus]=useState('active'),[owner,setOwner]=useState('all')
 const [error,setError]=useState(''),[notice,setNotice]=useState(''),[busy,setBusy]=useState(false)
 const [editingId,setEditingId]=useState(''),[editText,setEditText]=useState(''),[editExpected,setEditExpected]=useState(''),[editAction,setEditAction]=useState<'edit'|'correct'>('correct')
 const [showRecords,setShowRecords]=useState(false)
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
 const correct=async(id:string)=>{
  if(busy||!editText.trim())return
  setBusy(true);setError('');setNotice('')
  try{
   await post('/api/memories/'+encodeURIComponent(id)+'/'+editAction,{text:editText.trim(),expectedText:editExpected})
   setEditingId('');setEditText('')
   setNotice(t('memory.updated'))
   await memories.reload()
  }catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 const drop=async(id:string)=>{
  if(busy||!confirm(t('memory.delete')+'?'))return
  setBusy(true);setError('');setNotice('')
  try{await del('/api/memories/'+encodeURIComponent(id));await memories.reload()}catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 return <div className="mx-auto w-full max-w-[1320px] px-5 py-4 sm:px-7 lg:px-6 lg:pb-8">
  <Headline eyebrow={t('ui.eyebrow.memory')} title={t('memory.title')} description={t('memory.description')}/>
  <Notice message={error||memories.error||agents.error} retrying={memories.refreshing||agents.refreshing} onRetry={!error?()=>{void memories.reload();void agents.reload()}:undefined}/>
  {notice&&<div role="status" className="my-3 flex items-center gap-2 rounded-xl border border-success/20 bg-success-soft p-3 text-sm text-success"><Check size={16}/>{notice}</div>}
  <div className="grid grid-cols-1 items-start gap-5 xl:grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)]">
   <Panel className="min-w-0 p-5">
    <Subheading title={t('memory.new')} extra={<Action disabled={busy||!text.trim()} onClick={save}><Plus size={16}/> {t('memory.save')}</Action>}/>
    <FormField label={t('memory.content')}><TextArea rows={6} value={text} onChange={e=>setText(e.target.value)}/></FormField>
    <FormField label={t('memory.scope')}><SelectInput value={scope} onChange={e=>setScope(e.target.value)}><option value="shared">{t('memory.scope.shared')}</option>{agents.value.map(a=><option key={a.id} value={a.id}>{a.name}</option>)}</SelectInput></FormField>
    <p className="mt-4 text-sm text-muted">{t('memory.note')}</p>
   </Panel>
   <div>
    <Subheading title={t('memory.count',{count:filtered.length})}/>
    <div className="mb-4 grid gap-2 sm:grid-cols-2">
     <TextInput className="sm:col-span-2" aria-label={t('memory.searchAria')} value={query} onChange={e=>setQuery(e.target.value)} placeholder={t('memory.search')}/>
     <SelectInput aria-label={t('memory.statusAria')} value={status} onChange={e=>setStatus(e.target.value)}><option value="all">{t('memory.status.all')}</option>{Object.entries(statusLabels).map(([key,label])=><option key={key} value={key}>{t(label)}</option>)}</SelectInput>
     <SelectInput aria-label={t('memory.scopeAria')} value={owner} onChange={e=>setOwner(e.target.value)}><option value="all">{t('memory.owner.all')}</option><option value="shared">{t('memory.owner.shared')}</option><option value="session">{t('memory.owner.session')}</option>{owners.map(id=><option key={id} value={id}>{agentNames.get(id)??id}</option>)}</SelectInput>
    </div>
    <div className="flex flex-col gap-3">{filtered.slice(0,visibleLimit).map(m=><Panel key={m.id} className="min-w-0 p-4">
     <div className="mb-2 flex flex-wrap items-center gap-2"><BookOpenText size={18}/><strong>{ownerName(m)}</strong><span className="text-xs text-muted">{t(statusLabels[statusOf(m)] ?? 'memory.status.excluded')}</span>{statusOf(m)==='active'&&<Button type="button" size="icon" variant="ghost" className="ml-auto" disabled={busy} onClick={()=>{setEditingId(m.id);setEditText(m.text);setEditExpected(m.text);setEditAction(m.source==='user'?'edit':'correct');setError('')}} aria-label={t('memory.edit')}><Pencil size={16}/></Button>}<Button size="icon" variant="ghost" className={statusOf(m)==='active'?'':'ml-auto'} disabled={busy} onClick={()=>void drop(m.id)} aria-label={t('memory.delete')}><Trash2 size={16}/></Button></div>
     {editingId===m.id?<div className="grid gap-2">
      <TextArea rows={4} aria-label={t('memory.edit')} value={editText} onChange={event=>setEditText(event.target.value)}/>
      <p className="text-[11px] text-muted">{t('memory.editNote')}</p>
      <div className="flex flex-wrap gap-2"><Button type="button" variant="primary" disabled={busy||!editText.trim()||editText.trim()===m.text.trim()} onClick={()=>void correct(m.id)}><Check size={14}/> {t('memory.update')}</Button><Button type="button" variant="ghost" disabled={busy} onClick={()=>{setEditingId('');setEditText('')}}>{t('memory.cancel')}</Button></div>
     </div>:<p className="whitespace-pre-wrap">{m.text}</p>}
     <div className="mt-2 flex flex-wrap gap-x-3 text-xs text-muted"><span>{t('memory.source')} {sourceLabels[m.source??'user']?t(sourceLabels[m.source??'user'] as LocaleKey):m.source}</span><span>{t('memory.importance')} {typeof m.importance==='number'?m.importance.toFixed(2):t('memory.time.none')}</span><span>{t('memory.lastUsed')} {displayTime(m.lastUsedAt)}</span></div>
     <details className="mt-2 text-xs text-muted"><summary className="cursor-pointer">{t('memory.evidence')}</summary><div className="mt-2 grid gap-1 break-all"><span>{t('memory.created')} {displayTime(m.createdAt)}</span>{m.validFrom&&<span>{t('memory.validFrom')} {displayTime(m.validFrom)}</span>}{m.validUntil&&<span>{t('memory.validUntil')} {displayTime(m.validUntil)}</span>}{m.supersededAt&&<span>{t('memory.supersededAt')} {displayTime(m.supersededAt)}</span>}{m.supersededBy&&<span>{t('memory.supersededBy')} <code>{m.supersededBy}</code></span>}{m.changeKind&&<span>{t('memory.changeKind')} {m.changeKind}</span>}<span>{t('memory.verification')} {m.verification==='source_quote'?t('memory.verification.sourceQuote'):m.verification||t('memory.time.none')}</span>{m.partitionKey&&<span>{t('memory.workspace')} {m.partitionKey}</span>}{m.sessionId&&<span>{t('memory.sessionId')} {m.sessionId}</span>}{m.sourceMessageIds?.length?<span>{t('memory.sourceMessages')} {m.sourceMessageIds.map(id=><a key={id} className="underline" href={`/api/memory/source/${encodeURIComponent(id)}`} target="_blank" rel="noreferrer">{id} </a>)}</span>:null}{m.evidenceQuote&&<blockquote>{m.evidenceQuote}</blockquote>}{m.changeSourceMessageIds&&m.changeSourceMessageIds.length>0&&<><span>{t('memory.changeSource')}</span><SourceEvidence ids={m.changeSourceMessageIds}/></>}{m.changeEvidenceQuote&&<blockquote>{m.changeEvidenceQuote}</blockquote>}{m.archiveReason||m.forgetReason?<span>{t('memory.archiveReason')} {m.archiveReason??m.forgetReason}</span>:null}{m.expiresAt&&<span>{t('memory.expires')} {displayTime(m.expiresAt)}</span>}</div></details>
     <MemoryTransitionHistory id={m.id}/>
    </Panel>)}</div>
    {filtered.length>visibleLimit&&<Button variant="secondary" className="w-full" onClick={()=>setVisibleLimit(value=>value+40)}>{t('memory.showMore',{count:filtered.length-visibleLimit})}</Button>}
    {!memories.error&&!filtered.length&&<Panel className="p-6 text-center text-sm text-muted">{memories.loading?t('memory.loading'):t('memory.empty')}</Panel>}
   </div>
  </div>
  <details className="mt-6 rounded-xl border border-divider bg-surface p-4" onToggle={event=>setShowRecords(event.currentTarget.open)}>
   <summary className="cursor-pointer font-semibold">{t('memory.records')}</summary>
   {showRecords&&<LearningRecords/>}
  </details>
  <details className="mt-3 rounded-xl border border-divider bg-surface p-4">
   <summary className="cursor-pointer font-semibold">{t('memory.growth')}</summary>
   <GrowthDashboard/>
  </details>
 </div>
}

type MemoryView='memories'|'shared'|'personas'|'groups'|'harness'
function memoryViewFromHash():MemoryView{
 const view=workspaceView(window.location.hash,'memory')
 return view==='shared'||view==='personas'||view==='groups'||view==='harness'?view:'memories'
}

/** Memory is the single home for saved memories and prompt/persona editing. */
export function MemoryPage(){
 const en=useLocale()==='en';const tr=(ko:string,english:string)=>en?english:ko
 const [view,setView]=useState<MemoryView>(memoryViewFromHash)
 const [visited,setVisited]=useState<Set<MemoryView>>(()=>new Set([memoryViewFromHash()]))
 useEffect(()=>{
  const sync=()=>{
   const next=memoryViewFromHash()
   setView(next);setVisited(previous=>new Set([...previous,next]))
  }
  window.addEventListener('hashchange',sync);window.addEventListener('popstate',sync)
  return()=>{window.removeEventListener('hashchange',sync);window.removeEventListener('popstate',sync)}
 },[])
 const choose=(next:MemoryView)=>{
  setView(next);setVisited(previous=>new Set([...previous,next]))
  window.location.hash=next==='memories'?'#/memory':'#/memory?view='+next
 }
 return <>
  <div className="mx-auto w-full max-w-[1320px] px-5 pt-5 sm:px-7 lg:px-6">
   <ViewTabs value={view} onChange={choose} label={tr('기억과 지침','Memory and instructions')} options={[
    {id:'memories',label:tr('기억','Memories'),icon:BookOpenText},
    {id:'shared',label:tr('공통·시스템 지침','Shared & system instructions'),icon:FileText},
    {id:'personas',label:tr('AI·페르소나','AIs & personas'),icon:UsersRound},
    {id:'groups',label:tr('그룹 지침','Group instructions'),icon:UsersRound},
    {id:'harness',label:tr('실행 지침','Execution prompts'),icon:SlidersHorizontal},
   ]}/>
  </div>
  {visited.has('memories')&&<div hidden={view!=='memories'}><MemoryRecordsPage/></div>}
  {([...visited].some(item=>item!=='memories'))&&<div hidden={view==='memories'} className="mx-auto w-full max-w-[1320px] px-5 pb-8 sm:px-7 lg:px-6">
   {view==='harness'?<HarnessPromptsPanel/>:<PromptsPage section={view==='memories'?'shared':view} embedded/>}
  </div>}
 </>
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
