import {useCallback,useEffect,useMemo,useState} from 'react'
import {RefreshCw,Search} from 'lucide-react'
import {Button,TextInput} from '../components/Primitives'
import {Panel} from '../components/UI'
import {piApi} from '../pi-web'

type PiModel={id:string;provider:string;name?:string}
type PiModels={modelList:PiModel[];defaultModel?:{provider:string;modelId:string}}
type ProviderEntry={id:string;models:PiModel[]}
/** Native Pi provider/model catalogue, not a fabricated public provider registry. */
export function PiNativeProviderCatalog({onAuthenticate}:{onAuthenticate:()=>void}){
 const [rows,setRows]=useState<PiModel[]>([])
 const [loading,setLoading]=useState(true),[error,setError]=useState(''),[query,setQuery]=useState('')
 const load=useCallback(async()=>{
  setLoading(true);setError('')
  try{
   const response=await piApi('/api/models') as PiModels
   if(!Array.isArray(response.modelList))throw Error('Pi 모델 목록 형식 오류')
   setRows(response.modelList.filter((m):m is PiModel=>typeof m.provider==='string'&&typeof m.id==='string'))
  }catch(e){setError(e instanceof Error?e.message:String(e))}
  finally{setLoading(false)}
 },[])
 useEffect(()=>{void load()},[load])
 const providers=useMemo(()=>{
  const groups=new Map<string,PiModel[]>()
  for(const model of rows){
   const list=groups.get(model.provider)||[]
   list.push(model);groups.set(model.provider,list)
  }
  const needle=query.trim().toLowerCase()
  return [...groups.entries()].map(([id,models]):ProviderEntry=>({id,models})).filter(p=>!needle||(p.id+' '+p.models.map(x=>x.name||x.id).join(' ')).toLowerCase().includes(needle)).sort((a,b)=>a.id.localeCompare(b.id))
 },[rows,query])
 return <Panel className="space-y-3 p-4 sm:p-5" aria-label="Pi 제공자 모델 탐색">
  <div className="flex flex-wrap items-start justify-between gap-2">
   <div><h2 className="m-0 text-sm font-semibold">Pi 제공자·모델 탐색</h2><p className="mt-1 text-xs text-muted">순정 Pi가 실제로 인식하는 제공자와 모델 목록입니다. 사용 가능한 계정·모델을 선택하세요.</p></div>
   <Button size="sm" variant="ghost" disabled={loading} onClick={()=>void load()}><RefreshCw size={14}/>{loading?'조회 중':'새로고침'}</Button>
  </div>
  <label className="flex items-center gap-2"><Search size={16}/><TextInput aria-label="Pi 제공자 모델 검색" value={query} onChange={e=>setQuery(e.target.value)} placeholder="제공자·모델 검색"/></label>
  {error&&<p role="alert" className="text-xs text-rose-600">{error}</p>}
  {!loading&&!error&&<p className="text-xs text-muted">{providers.length}개 제공자 · Pi 등록 모델 {rows.length}개</p>}
  <div className="grid max-h-[560px] gap-3 overflow-auto sm:grid-cols-2">
   {providers.map(p=><div key={p.id} className="min-w-0 rounded-xl border border-divider bg-surface-soft p-3">
    <div className="flex flex-wrap items-center justify-between gap-2"><strong className="text-xs">{p.id}</strong><small className="text-xs text-muted">{p.models.length} models</small></div>
    <div className="mt-2 max-h-48 space-y-1 overflow-auto">
     {p.models.slice(0,30).map(m=><div className="flex items-center justify-between gap-2" key={p.id+'|'+m.id}>
      <span className="min-w-0 truncate text-[11px]" title={m.name||m.id}>{m.name||m.id}</span>
      <a className="shrink-0 text-[11px] font-semibold text-brand underline" href={'#/chat?provider='+encodeURIComponent(p.id)+'&model='+encodeURIComponent(m.id)}>대화</a>
     </div>)}
     {p.models.length>30&&<small className="text-[10px] text-muted">첫 30개 모델 표시 · 검색으로 다른 모델 선택</small>}
    </div>
   </div>)}
   {!loading&&!error&&!providers.length&&<p className="p-3 text-xs text-muted">현재 Pi에 등록된 제공자가 없습니다. 계정 인증에서 API 제공자를 먼저 연결하세요.</p>}
  </div>
  <Button variant="secondary" size="sm" onClick={onAuthenticate}>Pi 계정·모델 인증 연결</Button>
 </Panel>
}
