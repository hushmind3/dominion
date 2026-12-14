import {useEffect,useMemo,useState} from 'react'
import {Check,Copy,RotateCcw,Save,Search} from 'lucide-react'
import {get,post,ApiError} from '../../api'
import {Button,TextArea} from '../../components/Primitives'
import {Notice,Panel} from '../../components/UI'
import {tx} from '../../i18n/uiExtra'

type Template={id:string;title:string;category:string;location:string;default:string;text:string;revision:string;customized:boolean;legacy?:boolean;required:string[]}
type Catalog={items:Template[];scope:string;runtimeGuardsEditable:boolean}
const api='/api/settings/harness-prompts'
const categories=['전체','대화','에이전트','실행','판단','검증','복구','학습','로컬 모델']
const categoryLabel=(category:string)=>{
 if(category==='전체')return tx('harness.all.934dd2')
 if(category==='대화')return tx('harness.conversation.c65f61')
 if(category==='에이전트')return tx('harness.agent.475d33')
 if(category==='실행')return tx('harness.execution.74a23f')
 if(category==='판단')return tx('harness.judgment.9526b2')
 if(category==='검증')return tx('harness.verification.d2a74d')
 if(category==='복구')return tx('harness.recovery.278e35')
 if(category==='학습')return tx('harness.learning.4429fe')
 if(category==='로컬 모델')return tx('harness.local.model.18fc3c')
 return category
}

export function HarnessPromptsPanel(){
 const [items,setItems]=useState<Template[]>([])
 const [loading,setLoading]=useState(true),[busy,setBusy]=useState(false)
 const [selected,setSelected]=useState(''),[baseline,setBaseline]=useState(''),[baseRevision,setBaseRevision]=useState(''),[draft,setDraft]=useState('')
 const [filter,setFilter]=useState('전체'),[query,setQuery]=useState('')
 const [error,setError]=useState(''),[notice,setNotice]=useState(''),[conflict,setConflict]=useState(false)
 const current=items.find(item=>item.id===selected)
 const dirty=draft!==baseline
 const missing=(current?.required||[]).filter(key=>!draft.includes('{'+key+'}'))
 const visible=useMemo(()=>items.filter(item=>(filter==='전체'||item.category===filter)
  &&(item.title+' '+item.id+' '+item.location).toLowerCase().includes(query.trim().toLowerCase())),[items,filter,query])
 const adopt=(item:Template)=>{setSelected(item.id);setDraft(item.text);setBaseline(item.text);setBaseRevision(item.revision);setError('');setConflict(false)}
 const reload=async(first=false)=>{
  try{
   const data=await get<Catalog>(api)
   setItems(data.items)
   if(first&&data.items.length)adopt(data.items.find(item=>item.id==='chat.lightweight')||data.items[0])
   return data
  }catch(e){setError((e as Error).message);return undefined}
  finally{setLoading(false)}
 }
 useEffect(()=>{void reload(true)},[])
 const choose=(item:Template)=>{
  if(dirty&&!window.confirm(tx('harness.you.have.unsaved.changes.move.anyway.f1ba61')))return
  adopt(item);setNotice('')
 }
 const save=async(reset=false)=>{
  if(!current||busy||conflict)return
  if(reset&&(!current.customized||!window.confirm(tx('harness.restore.the.default.instructions.8f8cea'))))return
  if(!reset&&(!dirty||missing.length>0||draft.length>12000))return
  setBusy(true);setError('');setNotice('')
  try{
   const response=await post<Catalog>(api,{id:selected,expectedRevision:baseRevision,...(reset?{reset:true}:{text:draft})})
   setItems(response.items)
   const saved=response.items.find(item=>item.id===selected)
   if(saved)adopt(saved)
   else if(response.items.length)adopt(response.items.find(item=>item.id==='chat.lightweight')||response.items[0])
   setNotice(reset?tx('harness.restored.the.default.instructions.4b615a'):tx('harness.saved.it.will.apply.from.the.next.model.call.1a6ade'))
  }catch(e){
   setError((e as Error).message)
   if(e instanceof ApiError&&e.status===409){setConflict(true);await reload()}
  }finally{setBusy(false)}
 }
 const discard=()=>{if(current)adopt(current)}
 const rebase=()=>{if(current){setBaseline(current.text);setBaseRevision(current.revision);setConflict(false);setError('')}}
 const copy=async()=>{try{await navigator.clipboard.writeText(draft);setNotice(tx('harness.copied.the.text.you.are.editing.3dd93b'))}catch(e){setError((e as Error).message)}}
 if(loading)return <Panel className="p-6 text-sm text-muted">{tx('harness.loading.execution.instructions.172e1f')}</Panel>
 return <div className="space-y-4">
  <div className="flex flex-wrap items-start justify-between gap-3">
   <div><h2 className="text-lg font-bold">{tx('harness.execution.instructions.b61e67')}</h2>
    <p className="mt-1 max-w-2xl text-ui-xs leading-6 text-muted">{tx('harness.edit.the.actual.model.instructions.for.each.f881fb')}</p></div>
   <Button variant="secondary" disabled={busy} onClick={()=>void reload()}>{tx('harness.refresh.deb94a')}</Button>
  </div>
  <Notice message={error}/>
  {notice&&<p role="status" className="flex items-center gap-2 rounded-xl bg-status-success-surface px-4 py-3 text-ui-xs text-status-success"><Check size={15}/>{notice}</p>}
  <div className="grid gap-4 lg:grid-cols-[minmax(240px,290px)_minmax(0,1fr)]">
   <Panel className="min-w-0 p-3">
    <label className="relative block"><Search size={15} className="absolute left-3 top-3 text-muted"/>
     <input aria-label={tx('harness.search.instructions.89df1d')} placeholder={tx('harness.search.instruction.name.or.file.f85351')} value={query} onChange={e=>setQuery(e.target.value)} className="w-full rounded-xl border border-divider px-3 py-2.5 pl-9 text-ui-xs outline-none focus:border-muted-faint focus:ring-4 focus:ring-brand/10"/></label>
    <div className="mt-3 flex flex-wrap gap-1.5" role="group" aria-label={tx('harness.instruction.categories.3ec929')}>
     {categories.map(category=><button type="button" key={category} aria-pressed={filter===category} onClick={()=>setFilter(category)}
      className={'rounded-lg px-2.5 py-1.5 text-ui-tiny '+(filter===category?'bg-ink-soft text-white':'bg-canvas text-muted-placeholder')}>{categoryLabel(category)}</button>)}
    </div>
    <div className="mt-3 max-h-[560px] space-y-1 overflow-y-auto" role="list" aria-label={tx('harness.execution.instruction.list.2571da')}>
     {visible.map(item=><button key={item.id} type="button" role="listitem" aria-current={selected===item.id?'true':undefined}
      onClick={()=>choose(item)} className={'flex w-full items-center justify-between gap-2 rounded-xl px-3 py-2.5 text-left '+(selected===item.id?'bg-divider-soft':'hover:bg-canvas')}>
      <span className="min-w-0"><span className="block text-ui-xs font-semibold">{item.title}</span><small className="block truncate text-ui-micro text-muted">{item.id}</small></span>
      {item.customized&&<span className="rounded bg-divider px-1.5 py-0.5 text-ui-micro font-semibold">{item.legacy?tx('harness.previous.edit.99312c'):tx('harness.edited.e1407b')}</span>}
     </button>)}
     {visible.length===0&&<p className="p-4 text-ui-xs text-muted">{tx('harness.no.matching.instructions.adab3b')}</p>}
    </div>
   </Panel>
   {current?<Panel className="min-w-0 space-y-4 p-5">
    <div className="flex flex-wrap items-start justify-between gap-2">
     <div><p className="text-ui-tiny text-muted">{categoryLabel(current.category)} · {current.location}</p>
      <h3 className="mt-1 text-ui-lg font-bold">{current.title}</h3><p className="mt-1 text-ui-micro text-muted">{current.id} · {current.customized?tx('harness.customized.by.user.a4e520'):tx('harness.default.8cf63d')}</p></div>
     <Button variant="ghost" size="sm" onClick={()=>void copy()}><Copy size={14}/> {tx('harness.copy.a55b1e')}</Button>
    </div>
    {conflict&&<div role="alert" className="rounded-xl border border-status-warning/50 bg-status-warning-surface p-3 text-ui-xs">{tx('harness.the.original.was.changed.elsewhere.your.edit.6cc625')}
     <div className="mt-2 flex gap-2"><Button size="sm" variant="secondary" onClick={rebase}>{tx('harness.keep.my.edits.edb52b')}</Button><Button size="sm" variant="ghost" onClick={discard}>{tx('harness.use.new.original.1ee7d0')}</Button></div>
    </div>}
    <label className="block space-y-2"><span className="block text-ui-xs font-semibold">{tx('harness.instructions.sent.to.the.model.292281')}</span>
     <TextArea rows={14} spellCheck={false} aria-label={tx('harness.instructions.sent.to.the.model.292281')} value={draft} disabled={busy} onChange={e=>setDraft(e.target.value)} className="font-mono !text-ui-xs !leading-6"/></label>
    {current.required.length>0&&<p className="rounded-lg bg-surface-hover p-3 text-ui-tiny leading-5 text-muted-placeholder">
     {tx('harness.runtime.values.v0.c30259',{v0:current.required.map(key=>'{'+key+'}').join(', ')})}
     {missing.length>0&&<span className="block text-status-danger">{tx('harness.missing.v0.b3ee8d',{v0:missing.join(', ')})}</span>}</p>}
    <div className="flex flex-wrap items-center justify-between gap-2">
     <small className="text-muted">{tx('harness.v0.12.000.characters.7446e4',{v0:draft.length.toLocaleString()})}{dirty?' · '+tx('harness.unsaved.0bcdef'):''}</small>
     <div className="flex flex-wrap gap-2">
      <Button variant="ghost" onClick={discard} disabled={busy||(!dirty&&!conflict)}>{tx('harness.cancel.19b2d1')}</Button>
      <Button variant="secondary" onClick={()=>void save(true)} disabled={busy||conflict||!current.customized}><RotateCcw size={14}/> {tx('harness.default.8cf63d')}</Button>
      <Button variant="primary" onClick={()=>void save()} disabled={busy||conflict||!dirty||draft.length>12000||missing.length>0}><Save size={14}/> {tx('harness.save.1f1712')}</Button>
     </div>
    </div>
    <details className="rounded-xl border border-divider bg-surface-soft p-3">
     <summary className="cursor-pointer text-ui-xs font-semibold">{tx('harness.view.default.instructions.ec6809')}</summary>
     <pre className="mt-3 max-h-60 overflow-auto whitespace-pre-wrap break-words text-ui-tiny leading-6 text-muted-strong">{current.default}</pre>
    </details>
    <p className="text-ui-tiny text-muted">{tx('harness.saved.instructions.apply.from.the.next.model.58d5ab')}</p>
   </Panel>:<Panel className="p-6 text-ui-xs text-muted">{tx('harness.select.an.instruction.a40848')}</Panel>}
  </div>
 </div>
}
