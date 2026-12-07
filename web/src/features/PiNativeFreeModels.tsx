import {useCallback,useEffect,useMemo,useState} from 'react'
import {RefreshCw} from 'lucide-react'
import {Button,TextInput} from '../components/Primitives'
import {Panel} from '../components/UI'
import {piApi} from '../pi-web'

type CatalogCost={input?:number;output?:number;cacheRead?:number;cacheWrite?:number}
type PiModel={provider:string;id:string;name?:string;cost?:CatalogCost;free?:boolean}
type ModelResponse={modelList:PiModel[]}
const pricedFree=(model:PiModel)=>model.free===true||(
 typeof model.cost?.input==='number'&&typeof model.cost?.output==='number'&&
 model.cost.input===0&&model.cost.output===0
)
/** Native Pi cost metadata only; free quotas or availability are never inferred. */
export function PiNativeFreeModels(){
 const [rows,setRows]=useState<PiModel[]>([]),[loading,setLoading]=useState(true),[error,setError]=useState(''),[query,setQuery]=useState('')
 const load=useCallback(async()=>{
  setLoading(true);setError('')
  try{
   const response=await piApi('/api/models') as ModelResponse
   if(!Array.isArray(response.modelList))throw Error('Pi 모델 목록 형식 오류')
   setRows(response.modelList.filter((m):m is PiModel=>typeof m.id==='string'&&typeof m.provider==='string'))
  }catch(e){setError(e instanceof Error?e.message:String(e))}
  finally{setLoading(false)}
 },[])
 useEffect(()=>{void load()},[load])
 const known=rows.filter(pricedFree)
 const available=useMemo(()=>{
  const needle=query.trim().toLowerCase()
  return known.filter(m=>!needle||(m.provider+' '+m.id+' '+(m.name||'')).toLowerCase().includes(needle))
 },[known,query])
 return <Panel className="mb-4 space-y-3 p-4 sm:p-5">
  <div className="flex flex-wrap items-start justify-between gap-2">
   <div><h2 className="m-0 text-sm font-semibold">Pi 모델 비용 정보</h2>
    <p className="mt-1 text-xs text-muted">순정 Pi 모델 목록에 무료 또는 입력·출력 API 단가 0으로 표시된 항목만 보여줍니다. 제공 업체의 무료 사용 한도는 별도로 적용됩니다.</p>
   </div>
   <Button size="sm" variant="ghost" disabled={loading} onClick={()=>void load()}><RefreshCw size={13}/>{loading?'조회 중':'새로고침'}</Button>
  </div>
  <TextInput aria-label="Pi 0원 모델 검색" value={query} onChange={e=>setQuery(e.target.value)} placeholder="제공자 또는 모델 ID"/>
  {error&&<p role="alert" className="text-xs text-rose-600">{error}</p>}
  {!loading&&!error&&<p className="text-xs text-muted">Pi 모델 {rows.length}개 중 표시 단가 0 또는 무료 표기 {known.length}개 · 가격 미확인 모델은 무료로 표시하지 않습니다.</p>}
  <div className="grid max-h-[500px] gap-2 overflow-auto sm:grid-cols-2">
   {available.map(m=><div key={m.provider+'|'+m.id} className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-divider bg-surface-soft px-3 py-3">
    <div className="min-w-0"><strong className="block truncate text-xs">{m.name||m.id}</strong><small className="block break-all text-[11px] text-muted">{m.provider} / {m.id}</small></div>
    <a className="text-xs font-semibold text-brand underline" href={'#/chat?provider='+encodeURIComponent(m.provider)+'&model='+encodeURIComponent(m.id)}>이 모델로 대화</a>
   </div>)}
   {!loading&&!error&&!available.length&&<p className="py-4 text-xs text-muted">Pi에 무료 또는 단가 0으로 표기된 모델이 없습니다. 모델 제공자의 무료 한도와 실제 API 가격을 직접 확인하세요.</p>}
  </div>
 </Panel>
}
