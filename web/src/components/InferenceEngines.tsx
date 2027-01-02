import {useCallback,useEffect,useMemo,useState} from 'react'
import {Check,ChevronDown,ChevronUp,Cpu,Download,ExternalLink,LoaderCircle,RefreshCw} from 'lucide-react'
import {get,post} from '../api'
import {Button} from './Primitives'
import {Notice} from './UI'
import {useLocale} from '../i18n'

type EngineItem={
  id:string;name:string;formats:string[];installed:boolean;path?:string|null;
  installable:boolean;installing:boolean;installMethod:string;version?:string;
  url?:string;requirement?:string;recommended?:boolean;
}
type Setup={status?:string;engine?:string;file?:string;error?:string;downloaded?:number;total?:number}
type Runtimes={
  hardware?:{platform?:string;arch?:string;appleSilicon?:boolean;chip?:string|null;macosVersion?:string|null};
  recommended?:string[];items:EngineItem[];setup?:Setup;
}
// Speech engines stay in the runtime API for voice setup; this panel is only
// the local LLM inference engines.
const VOICE_ENGINES=new Set(['whisper-cpp','piper'])
const BUSY_STATUSES=new Set(['checking','downloading','extracting','verifying'])

export function InferenceEngines(){
  const english=useLocale()==='en'
  const [data,setData]=useState<Runtimes>({items:[]})
  const [error,setError]=useState('')
  const [busy,setBusy]=useState('')
  const [showOthers,setShowOthers]=useState(false)
  const [loading,setLoading]=useState(true)
  const refresh=useCallback(async()=>{
    try{setData(await get<Runtimes>('/api/model-library/runtimes'));setError('')}
    catch(e){setError((e as Error).message)}
    finally{setLoading(false)}
  },[])
  useEffect(()=>{void refresh()},[refresh])
  const setupActive=BUSY_STATUSES.has(data.setup?.status||'')
  const anyInstalling=setupActive||data.items.some(item=>item.installing)
  useEffect(()=>{
    if(!anyInstalling)return
    const timer=window.setInterval(()=>{void refresh()},2500)
    return ()=>window.clearInterval(timer)
  },[anyInstalling,refresh])
  const install=async(item:EngineItem)=>{
    if(busy||anyInstalling)return
    setBusy(item.id);setError('')
    try{await post('/api/model-library/runtime/install',{engine:item.id});await refresh()}
    catch(e){setError((e as Error).message)}
    finally{setBusy('')}
  }
  const engines=useMemo(()=>data.items.filter(item=>!VOICE_ENGINES.has(item.id)),[data.items])
  const recommendedIds=data.recommended||[]
  const recommended=useMemo(()=>engines.filter(item=>recommendedIds.includes(item.id)).sort((a,b)=>(Number(b.installed)-Number(a.installed))||(recommendedIds.indexOf(a.id)-recommendedIds.indexOf(b.id))),[engines,recommendedIds])
  const others=useMemo(()=>engines.filter(item=>!recommendedIds.includes(item.id)),[engines,recommendedIds])
  const hardware=data.hardware
  const hardwareLabel=[hardware?.chip,hardware?.macosVersion?'macOS '+hardware.macosVersion:null,hardware?.appleSilicon?'Apple Silicon':hardware?.platform]
    .filter(Boolean).join(' · ')
  const setup=data.setup
  const percent=Math.round((setup?.downloaded||0)/Math.max(1,setup?.total||0)*100)

  const card=(item:EngineItem)=>{
    const active=Boolean(item.installing)||(setupActive&&setup?.engine===item.id)
    return <div key={item.id} className="flex min-w-0 flex-col gap-3 rounded-xl border border-divider bg-white p-4">
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 items-center gap-3">
          <span className="grid size-10 shrink-0 place-items-center rounded-lg bg-brand-subtle text-brand"><Cpu size={20}/></span>
          <div className="min-w-0">
            <strong className="block text-ui-sm text-ink">{item.name}</strong>
            <small className="block text-ui-micro text-muted">{(item.formats||[]).join(' · ')}{item.requirement?' · '+item.requirement:''}</small>
          </div>
        </div>
        <div className="flex shrink-0 flex-col items-end gap-1">
          <span className={'rounded px-2 py-0.5 text-ui-micro font-semibold '+(item.installed?'bg-emerald-50 text-emerald-700':'bg-surface-warm text-muted')}>
            {item.installed?(english?'Installed':'설치됨'):(english?'Not installed':'미설치')}
          </span>
          {item.recommended&&<span className="rounded bg-brand-subtle px-2 py-0.5 text-ui-micro font-semibold text-brand-hover">{english?'Recommended':'추천'}</span>}
        </div>
      </div>
      {active?<div>
        <div className="flex items-center justify-between text-ui-micro text-muted">
          <span>{item.name} · {english?'Installing':'설치 중'}{setup?.file?' · '+setup.file:''}</span>
          <span>{setup?.total?percent+'%':''}</span>
        </div>
        <div className="mt-1 h-1.5 overflow-hidden rounded-full bg-divider"><div className="h-full bg-brand" style={{width:Math.max(4,percent)+'%'}}/></div>
      </div>:null}
      {item.path&&<code className="block max-w-full truncate rounded bg-surface-hover px-2 py-1 text-ui-micro text-muted" title={item.path}>{item.path}</code>}
      {item.version&&<small className="text-ui-micro text-muted">{english?'Version':'버전'} {item.version}</small>}
      <div className="mt-auto flex items-center justify-between gap-2 border-t border-divider-soft pt-3">
        <small className="min-w-0 truncate text-ui-micro text-muted">
          {item.installed?(item.recommended?(english?'Ready on this Mac':'이 Mac에서 사용 가능'):(english?'Detected':'감지됨')):
            item.installable?(english?'Installs automatically.':'클릭하면 자동으로 내려받아 설치합니다.'):(english?'External install':'외부 설치')}
        </small>
        {!item.installed&&!active&&(item.installable
          ?<Button size="sm" variant="secondary" disabled={Boolean(busy)||anyInstalling} onClick={()=>void install(item)}>
            {busy===item.id?<LoaderCircle size={13} className="animate-spin"/>:<Download size={13}/>}
            {english?'Install':'설치'}
          </Button>
          :item.url?<a className="inline-flex items-center gap-1 text-ui-tiny font-semibold text-brand hover:underline" href={item.url} target="_blank" rel="noreferrer">{english?'Download':'받는 곳'} <ExternalLink size={12}/></a>:null)}
        {item.installed&&!active&&<Check size={15} className="shrink-0 text-emerald-600"/>}
      </div>
    </div>
  }

  return <section aria-label={english?'Inference engines':'추론 엔진'} className="rounded-2xl border border-divider bg-surface p-4 sm:p-5">
    <div className="mb-4 flex flex-wrap items-start justify-between gap-3">
      <div className="min-w-0">
        <h2 className="m-0 text-ui-lg font-bold text-ink">{english?'Inference engines':'추론 엔진'}</h2>
        <p className="mt-1 text-ui-xs leading-5 text-muted">
          {english
            ?'Only the engines this Mac can actually run are listed. Local models run on your machine and never leave it.'
            :'이 Mac에서 실제로 돌릴 수 있는 엔진만 보여줍니다. 로컬 모델은 이 기기에서만 실행되고 밖으로 나가지 않습니다.'}
        </p>
      </div>
      <div className="flex flex-wrap items-center gap-2">
        {hardwareLabel&&<span className="rounded-full border border-divider bg-white px-3 py-1 text-ui-tiny font-medium text-muted-strong">{hardwareLabel}</span>}
        <Button size="sm" variant="ghost" disabled={loading} onClick={()=>void refresh()} aria-label={english?'Refresh engines':'엔진 상태 새로고침'}>
          <RefreshCw size={13} className={loading?'animate-spin':''}/>{english?'Refresh':'새로고침'}
        </Button>
      </div>
    </div>
    {error&&<div className="mb-3"><Notice message={error}/></div>}
    {recommended.length>0&&<div className="grid gap-3 lg:grid-cols-2">{recommended.map(card)}</div>}
    {others.length>0&&<details className="mt-4" open={showOthers} onToggle={event=>setShowOthers((event.target as HTMLDetailsElement).open)}>
      <summary className="flex cursor-pointer items-center gap-1.5 text-ui-xs font-semibold text-muted-strong">
        {showOthers?<ChevronUp size={14}/>:<ChevronDown size={14}/>}
        {english?'Other engines':'다른 엔진'} · {others.length}
      </summary>
      <div className="mt-3 grid gap-3 lg:grid-cols-2">{others.map(card)}</div>
    </details>}
    {!loading&&!engines.length&&<p className="text-ui-xs text-muted">{english?'No supported engines were found for this machine.':'이 기기에서 지원되는 엔진이 없습니다.'}</p>}
  </section>
}
