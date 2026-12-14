import {formatDateTime} from '../../i18n'
import {useState} from 'react'
import {post} from '../../api'
import {Button} from '../../components/Primitives'
import {Notice,useRemote} from '../../components/UI'
import {statusLabel} from '../../components/StatusPill'
import {tx} from '../../i18n/uiExtra'

type Rec=Record<string,any>
type Row={key:string;title:string;subtitle?:string;tags:string[];facts:[string,string][];raw:Rec}
const sources=[
 {label:()=>tx('learnrec.experience.844b8a'),endpoint:'/api/experience'},
 {label:()=>tx('learnrec.improvements.b4502a'),endpoint:'/api/improvements'},
] as const
const str=(value:any)=>typeof value==='string'?value:typeof value==='number'?String(value):''
const count=(value:any)=>typeof value==='number'?value:undefined
const list=(value:any)=>Array.isArray(value)?value.map(str).filter(Boolean):[]
const facts=(items:[string,string][])=>items.filter(([,value])=>!!value) as [string,string][]
const rate=(successes:any,uses:any)=>{
 const total=count(uses)??0
 if(!total)return ''
 const wins=count(successes)??0
 return `${Math.round(wins/total*100)}% (${wins}/${total})`
}
const when=(value:any)=>{
 const text=str(value)
 return text&&Number.isFinite(Date.parse(text))?formatDateTime(text):text
}
const fallback=(rec:Rec,index:number):Row=>({
 key:str(rec.id)||String(index),
 title:str(rec.name)||str(rec.title)||str(rec.text)||str(rec.lesson)||str(rec.id)||tx('learnrec.record.d84b6f'),
 tags:[str(rec.status),str(rec.kind)].filter(Boolean),
 facts:Object.entries(rec).filter(([,value])=>['string','number','boolean'].includes(typeof value)).slice(0,8).map(([key,value])=>[key,String(value)] as [string,string]),
 raw:rec,
})
const experience=(rec:Rec,index:number):Row=>({
 key:str(rec.id)||`experience-${index}`,
 title:str(rec.lesson)||str(rec.request)||str(rec.id)||tx('learnrec.experience.844b8a'),
 subtitle:str(rec.request)&&str(rec.request)!==str(rec.lesson)?str(rec.request):undefined,
 tags:[str(rec.outcome),str(rec.status),str(rec.scope)].filter(Boolean),
 facts:facts([
  [tx('learnrec.avoid.8ef4da'),str(rec.avoid)],
  [tx('learnrec.tools.b80ec2'),list(rec.tools).join(', ')],
  [tx('learnrec.occurrences.827c85'),count(rec.occurrences)!==undefined?tx('learnrec.v0.times.4f4c72',{v0:count(rec.occurrences)??0}):'' ],
  [tx('learnrec.reuse.275b16'),count(rec.uses)!==undefined?tx('learnrec.v0.times.4f4c72',{v0:count(rec.uses)??0}):''],
  [tx('learnrec.evidence.messages.0433f1'),String(list(rec.evidenceMessageIds).length||'')],
  [tx('learnrec.last.seen.ae9ecf'),when(rec.lastSeenAt)],
  [tx('learnrec.recorded.at.8c400c'),when(rec.createdAt)],
 ]),
 raw:rec,
})
const improvement=(rec:Rec,index:number):Row=>({
 key:str(rec.id)||`improvement-${index}`,
 title:str(rec.text)||str(rec.rationale)||str(rec.id)||tx('learnrec.improvements.b4502a'),
 tags:[str(rec.kind),str(rec.status),str(rec.evidenceGrade),str(rec.rollout)].filter(Boolean),
 facts:facts([
  [tx('learnrec.rationale.5d00ad'),str(rec.rationale)],
  [tx('learnrec.success.rate.5f3955'),rate(rec.successes,rec.uses)],
  [tx('learnrec.failures.732fe3'),count(rec.failures)!==undefined?tx('learnrec.v0.times.4f4c72',{v0:count(rec.failures)??0}):''],
  [tx('learnrec.baseline.success.rate.cb7a0e'),typeof rec.baselineSuccess==='number'?`${Math.round(rec.baselineSuccess*100)}%`:''],
  [tx('learnrec.last.observed.9c3d48'),when(rec.lastObservedAt)],
  [tx('learnrec.rolled.back.at.5b4885'),when(rec.rolledBackAt)],
  [tx('learnrec.reason.63c279'),str(rec.reason)],
 ]),
 raw:rec,
})
const normalize=(source:number,data:any):Row[]=>{
 if(!data)return []
 const records:Rec[]=Array.isArray(data)?data:Array.isArray(data.items)?data.items:null
 if(!records)return [fallback(data,0)]
 return records.map((rec,index)=>source===0?experience(rec,index):source===1?improvement(rec,index):fallback(rec,index))
}

export function LearningRecords(){
 const [source,setSource]=useState(0)
 const data=useRemote<any>(sources[source].endpoint,null)
 const [limit,setLimit]=useState(20)
 const [busy,setBusy]=useState(false),[error,setError]=useState('')
 const decide=async(id:string,action:'approve'|'reject')=>{
  if(busy||!id||!window.confirm(action==='approve'?tx('learnrec.adopt.this.improvement.e573e8'):tx('learnrec.reject.this.improvement.58cd5a')))return
  setBusy(true);setError('');try{await post('/api/improvements/'+encodeURIComponent(id)+'/'+action,{});await data.reload()}catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 const rows=normalize(source,data.value)
 return <div className="mt-3 grid gap-2">
  <div className="flex flex-wrap gap-2">{sources.map((item,i)=><Button key={item.endpoint} variant={source===i?'primary':'ghost'} onClick={()=>{setSource(i);setLimit(20)}}>{item.label()}</Button>)}</div>
  {<>
  <Notice message={error||data.error}/>
  {data.loading?<p>{tx('learnrec.loading.records.5bf219')}</p>:!data.error&&!rows.length?<p>{tx('learnrec.no.saved.records.bf2a60')}</p>:rows.slice(0,limit).map(row=><details key={row.key} className="rounded-lg border border-divider-soft p-2">
   <summary className="cursor-pointer text-sm"><strong>{row.title}</strong>{row.subtitle&&<span className="text-muted"> · {row.subtitle}</span>}{row.tags.map(tag=><span key={tag} className="ml-2 rounded bg-brand-subtle px-1.5 py-0.5 text-ui-micro font-semibold text-brand-hover">{statusLabel(tag)}</span>)}</summary>
   {row.facts.length>0&&<dl className="mt-2 grid grid-cols-1 gap-1 text-xs sm:grid-cols-[9rem_minmax(0,1fr)]">{row.facts.map(([label,value])=><div key={label} className="contents"><dt className="font-semibold text-muted">{label}</dt><dd className="break-all text-ink-warm">{value}</dd></div>)}</dl>}
   {source===1&&row.raw.status==='proposed'&&typeof row.raw.id==='string'&&<div className="mt-2 flex gap-2"><Button size="sm" disabled={busy||!!data.error} onClick={()=>void decide(row.raw.id,'approve')}>{tx('learnrec.adopt.9e6e0e')}</Button><Button size="sm" variant="danger" disabled={busy||!!data.error} onClick={()=>void decide(row.raw.id,'reject')}>{tx('learnrec.reject.09797e')}</Button></div>}
   <details className="mt-2 text-xs text-ink-muted"><summary className="cursor-pointer">{tx('learnrec.original.record.98f7b9')}</summary><pre className="mt-2 max-h-64 overflow-auto whitespace-pre-wrap break-all">{JSON.stringify(row.raw,null,2)}</pre></details>
  </details>)}
  {rows.length>limit&&<Button variant="secondary" onClick={()=>setLimit(n=>n+20)}>{tx('learnrec.show.more.dcd42d')}</Button>}
  </>}
 </div>
}
