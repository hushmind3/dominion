import {piWebEnabled} from '../../pi-web'
import {post} from '../../api'
import {formatDateTime} from '../../i18n'
import {useState} from 'react'
import {Button} from '../../components/Primitives'
import {Notice,useRemote} from '../../components/UI'

type Rec=Record<string,any>
type Row={key:string;title:string;subtitle?:string;tags:string[];facts:[string,string][];raw:Rec}
const sources=[
 {label:'경험',endpoint:'/api/experience'},
 {label:'개선안',endpoint:'/api/improvements'},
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
 title:str(rec.name)||str(rec.title)||str(rec.text)||str(rec.lesson)||str(rec.id)||'기록',
 tags:[str(rec.status),str(rec.kind)].filter(Boolean),
 facts:Object.entries(rec).filter(([,value])=>['string','number','boolean'].includes(typeof value)).slice(0,8).map(([key,value])=>[key,String(value)] as [string,string]),
 raw:rec,
})
const experience=(rec:Rec,index:number):Row=>({
 key:str(rec.id)||`experience-${index}`,
 title:str(rec.lesson)||str(rec.request)||str(rec.id)||'경험',
 subtitle:str(rec.request)&&str(rec.request)!==str(rec.lesson)?str(rec.request):undefined,
 tags:[str(rec.outcome),str(rec.status),str(rec.scope)].filter(Boolean),
 facts:facts([
  ['피할 점',str(rec.avoid)],
  ['도구',list(rec.tools).join(', ')],
  ['발생',count(rec.occurrences)!==undefined?`${count(rec.occurrences)}회`:'' ],
  ['재사용',count(rec.uses)!==undefined?`${count(rec.uses)}회`:''],
  ['근거 메시지',String(list(rec.evidenceMessageIds).length||'')],
  ['최근 확인',when(rec.lastSeenAt)],
  ['기록 시각',when(rec.createdAt)],
 ]),
 raw:rec,
})
const improvement=(rec:Rec,index:number):Row=>({
 key:str(rec.id)||`improvement-${index}`,
 title:str(rec.text)||str(rec.rationale)||str(rec.id)||'개선안',
 tags:[str(rec.kind),str(rec.status),str(rec.evidenceGrade),str(rec.rollout)].filter(Boolean),
 facts:facts([
  ['근거',str(rec.rationale)],
  ['성공률',rate(rec.successes,rec.uses)],
  ['실패',count(rec.failures)!==undefined?`${count(rec.failures)}회`:''],
  ['기준 성공률',typeof rec.baselineSuccess==='number'?`${Math.round(rec.baselineSuccess*100)}%`:''],
  ['최근 관측',when(rec.lastObservedAt)],
  ['롤백 시각',when(rec.rolledBackAt)],
  ['사유',str(rec.reason)],
 ]),
 raw:rec,
})
const normalize=(source:number,data:any):Row[]=>{
 if(!data)return []
 const records:Rec[]=Array.isArray(data)?data:Array.isArray(data.items)?data.items:[]
 return records.map((rec,index)=>source===0?experience(rec,index):improvement(rec,index))
}

export function LearningRecords(){
 const [source,setSource]=useState(0)
 const data=useRemote<any>(sources[source].endpoint,null)
 const [limit,setLimit]=useState(20)
 const rows=normalize(source,data.value)
 const [decisionError,setDecisionError]=useState(''),[busy,setBusy]=useState('')
 const decide=async(id:string,action:string)=>{setBusy(id);setDecisionError('');try{await post('/api/improvements/'+encodeURIComponent(id)+'/'+action,{});await data.reload()}catch(e){setDecisionError((e as Error).message)}finally{setBusy('')}}
 return <div className="mt-3 grid gap-2">
  <div className="flex flex-wrap gap-2">{sources.map((item,i)=><Button key={item.label} variant={source===i?'primary':'ghost'} onClick={()=>{setSource(i);setLimit(20)}}>{item.label}</Button>)}</div>
  <Notice message={data.error||decisionError}/> {source===1&&piWebEnabled&&<p className="text-xs text-muted">실제 완료 조건 실패에서 관찰된 개선안입니다. 승인 시 같은 작업 폴더·에이전트·조건에만 참고 지침으로 적용합니다. 모델 성능 향상이 실험으로 증명된 것은 아닙니다.</p>}
  {data.loading?<p>기록을 불러오는 중…</p>:!data.error&&!rows.length?<p>저장된 기록이 없습니다.</p>:rows.slice(0,limit).map(row=><details key={row.key} className="rounded-lg border border-divider-soft p-2">
   <summary className="cursor-pointer text-sm"><strong>{row.title}</strong>{row.subtitle&&<span className="text-muted"> · {row.subtitle}</span>}{row.tags.map(tag=><span key={tag} className="ml-2 rounded bg-brand-wash px-1.5 py-0.5 text-[10px] font-semibold text-brand-hover">{tag}</span>)}</summary>
   {row.facts.length>0&&<dl className="mt-2 grid grid-cols-1 gap-1 text-xs sm:grid-cols-[9rem_minmax(0,1fr)]">{row.facts.map(([label,value])=><div key={label} className="contents"><dt className="font-semibold text-muted">{label}</dt><dd className="break-all text-ink-tone">{value}</dd></div>)}</dl>}
   {source===1&&piWebEnabled&&<div className="mt-2 flex gap-2"><Button size="sm" variant="secondary" disabled={!!busy||row.raw.status==='adopted'} onClick={()=>void decide(row.key,'approve')}>채택</Button><Button size="sm" variant="ghost" disabled={!!busy||row.raw.status==='rejected'} onClick={()=>void decide(row.key,'reject')}>제외</Button></div>}
   <details className="mt-2 text-xs text-[#5C544A]"><summary className="cursor-pointer">원본 JSON</summary><pre className="mt-2 max-h-64 overflow-auto whitespace-pre-wrap break-all">{JSON.stringify(row.raw,null,2)}</pre></details>
  </details>)}
  {rows.length>limit&&<Button variant="secondary" onClick={()=>setLimit(n=>n+20)}>더 보기</Button>}
 </div>
}
