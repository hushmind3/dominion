import {useCallback,useEffect,useMemo,useState} from 'react'
import {HardDrive,RefreshCw} from 'lucide-react'
import {Button,TextInput} from '../components/Primitives'
import {Panel} from '../components/UI'
import {piApi,isLocalModelAddress} from '../pi-web'

type NativeModel={id:string;provider:string;name?:string;contextWindow?:number;reasoning?:boolean}
type NativeModelsResponse={modelList:NativeModel[];defaultModel?:{provider?:string;modelId?:string}}
type ProviderConfig={name?:string;baseUrl?:string;api?:string}
type NativeConfig={providers?:Record<string,ProviderConfig>}
const nativeLocal=(value:string)=>/^(?:ollama|lmstudio|lm-studio|llama-cpp|llamacpp|vllm|mlx|local)(?:$|[-_])/i.test(value)

/** Native Pi models only: no retired Rust download or runtime-service endpoints. */
export function PiNativeLocalModels(){
 const [models,setModels]=useState<NativeModel[]>([])
 const [configs,setConfigs]=useState<Record<string,ProviderConfig>>({})
 const [loading,setLoading]=useState(true),[error,setError]=useState(''),[query,setQuery]=useState('')
 const load=useCallback(async()=>{
  setLoading(true);setError('')
  try{
   const [modelsResponse,configResponse]=await Promise.all([
    piApi('/api/models') as Promise<NativeModelsResponse>,
    piApi('/api/models-config') as Promise<NativeConfig>,
   ])
   if(!Array.isArray(modelsResponse.modelList))throw Error('Pi 모델 응답 형식 오류')
   setModels(modelsResponse.modelList)
   setConfigs(configResponse.providers||{})
  }catch(e){setError(e instanceof Error?e.message:String(e))}
  finally{setLoading(false)}
 },[])
 useEffect(()=>{void load();const refresh=()=>void load();window.addEventListener('dominion-refresh',refresh);window.addEventListener('dominion-data-change',refresh);return()=>{window.removeEventListener('dominion-refresh',refresh);window.removeEventListener('dominion-data-change',refresh)}},[load])
 const local=useMemo(()=>models.filter(model=>{
  const config=configs[model.provider]
  return nativeLocal(model.provider)||isLocalModelAddress(String(config?.baseUrl||''))
 }).filter(model=>{
  const needle=query.trim().toLowerCase()
  return !needle||(model.id+' '+model.provider+' '+(model.name||'')).toLowerCase().includes(needle)
 }),[models,configs,query])
 const providers=[...new Set(local.map(model=>model.provider))]
 return <Panel className="p-4 sm:p-5 space-y-3" aria-label="Pi 로컬 모델">
  <div className="flex flex-wrap items-center justify-between gap-3">
   <div><h2 className="m-0 flex items-center gap-2 text-sm font-semibold"><HardDrive size={17}/> Pi 로컬 모델</h2>
    <p className="mt-1 text-xs text-muted">Pi 원본이 인식하는 로컬 API 제공자와 모델을 조회합니다. 실제 실행은 Pi가 담당합니다.</p>
   </div>
   <Button variant="secondary" size="sm" disabled={loading} onClick={()=>void load()}><RefreshCw size={14}/>{loading?'조회 중':'새로고침'}</Button>
  </div>
  <TextInput aria-label="Pi 로컬 모델 검색" value={query} onChange={e=>setQuery(e.target.value)} placeholder="Ollama, LM Studio, 모델 ID"/>
  {error&&<p role="alert" className="text-xs text-rose-600">{error}</p>}
  {!loading&&!error&&<p className="text-xs text-muted">Pi 로컬 제공자 {providers.length}개 · 등록 모델 {local.length}개</p>}
  <div className="max-h-[420px] space-y-2 overflow-auto">
   {local.map(model=><div key={model.provider+'|'+model.id} className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-divider bg-surface-soft p-3">
    <div className="min-w-0">
     <strong className="block truncate text-xs text-ink-strong">{model.name||model.id}</strong>
     <span className="mt-1 block break-all text-[11px] text-muted">{model.provider} / {model.id}</span>
     {model.contextWindow&&<small className="text-[10px] text-muted">context {model.contextWindow.toLocaleString()}</small>}
    </div>
    <a className="text-xs font-semibold text-brand underline" href={'#/chat?provider='+encodeURIComponent(model.provider)+'&model='+encodeURIComponent(model.id)}>이 모델로 대화</a>
   </div>)}
   {!loading&&!error&&!local.length&&<p className="py-4 text-xs text-muted">현재 Pi에서 선택 가능한 로컬 모델이 없습니다. 아래 연결에서 서버 주소와 정확한 모델 ID를 등록하세요. 이미 등록한 모델이 보이지 않으면 설정을 열고 저장한 후 새로고침하세요.</p>}
  </div>
  <p className="text-[11px] text-muted">모델 다운로드와 서버 구동은 Ollama, LM Studio, llama.cpp 등 해당 실행기에서 관리합니다. 여기서는 설치·구동 성공을 추정하지 않습니다.</p>
 </Panel>
}
