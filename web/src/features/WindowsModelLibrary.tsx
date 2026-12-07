import {useCallback,useEffect,useState} from 'react'
import {Button,TextInput,Card} from '../components/Primitives'
import {refresh} from '../components/UI'
type Item={id:string;name:string;path:string;size:number;source:string}
type Job={id:string;kind:string;status:string;progress:number;total:number;message:string}
type Runtime={status:string;model?:string;provider?:string;log?:string}
type State={platform:string;engine:string|null;directory:string;library:Item[];jobs:Job[];runtime:Runtime}
type Option={name:string;size:number;files:{name:string}[]}
type Detail={repo:string;revision:string;options:Option[]}
type Server={engine:string;baseUrl:string;online:boolean;models:string[]}
const api=async <T,>(path:string,body?:unknown):Promise<T>=>{
 const r=await fetch('/product-api/local-models'+path,{cache:'no-store',...(body===undefined?{}:{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(body)})})
 const d=await r.json();if(!r.ok)throw Error(d.error||'HTTP '+r.status);return d as T
}
const size=(n:number)=>n?((n/1024**3).toFixed(2)+' GB'):'크기 미상'
export function WindowsModelLibrary({view='local'}:{view?:'local'|'search'}){
 const [state,setState]=useState<State>(),[error,setError]=useState(''),[busy,setBusy]=useState(false),[path,setPath]=useState(''),[directory,setDirectory]=useState('')
 const [q,setQ]=useState(''),[results,setResults]=useState<{id:string;downloads:number;gated:boolean}[]>([]),[detail,setDetail]=useState<Detail>(),[searched,setSearched]=useState(false)
 const [servers,setServers]=useState<Server[]>([]),[context,setContext]=useState('8192'),[maxTokens,setMaxTokens]=useState('2048'),[gpu,setGpu]=useState('99'),[reasoning,setReasoning]=useState(false),[connected,setConnected]=useState<{provider:string;model:string}>()
 const load=useCallback(async()=>{setState(await api<State>(''))},[])
 useEffect(()=>{let alive=true;const poll=()=>api<State>('').then(s=>{if(alive)setState(s)}).catch(e=>{if(alive)setError(e.message)});void poll();const t=setInterval(poll,1500);return()=>{alive=false;clearInterval(t)}},[])
 const run=async(fn:()=>Promise<unknown>)=>{setBusy(true);setError('');try{await fn();await load()}catch(e){setError(e instanceof Error?e.message:String(e))}finally{setBusy(false)}}
 const options=()=>({context:Number(context),maxTokens:Number(maxTokens),gpuLayers:Number(gpu),reasoning})
 const search=()=>run(async()=>{setDetail(undefined);setResults(await api<typeof results>('/search?q='+encodeURIComponent(q)));setSearched(true)})
 const select= (repo:string)=>run(async()=>setDetail(await api<Detail>('/info?repo='+encodeURIComponent(repo))))
 const jobRunning=state?.jobs.some(j=>j.status==='running')
 const runtime=state?.runtime
 useEffect(()=>{if(runtime?.status==='running')refresh('/api/providers','/api/agents')},[runtime?.status,runtime?.provider,runtime?.model])
 return <div className="space-y-3">
  {error&&<p role="alert" className="rounded-lg border border-rose-200 bg-rose-50 p-3 text-xs text-rose-700">{error}</p>}
  {view==='search'&&<Card className="space-y-3">
   <h2 className="text-sm font-semibold">허깅페이스 GGUF 모델 탐색</h2>
   <p className="text-xs text-muted">공개 모델은 API 키 없이 검색하고 다운로드합니다. 제한된 모델은 지원하지 않습니다.</p>
   <div className="flex gap-2"><TextInput value={q} onChange={e=>setQ(e.target.value)} onKeyDown={e=>{if(e.key==='Enter')void search()}} placeholder="Qwen, Gemma, DeepSeek, 저장소 이름"/><Button disabled={busy} onClick={()=>void search()}>검색</Button></div>
   <div className="flex flex-wrap items-center gap-2"><TextInput className="flex-1 min-w-48" value={directory} onChange={e=>setDirectory(e.target.value)} placeholder="다운로드 저장 폴더 (비우면 기본 위치)"/><Button disabled={busy||state?.platform!=='win32'} onClick={()=>void run(async()=>{const v=await api<{path:string}>('/pick',{folder:true});if(v.path)setDirectory(v.path)})}>저장 폴더 선택</Button></div>
   <div className="grid gap-3 md:grid-cols-2"><div className="max-h-[520px] overflow-auto space-y-1">{results.map(m=><button type="button" key={m.id} className="block w-full rounded-lg border border-divider p-2 text-left text-xs break-all hover:bg-surface-hover" disabled={busy} onClick={()=>void select(m.id)}>{m.id}<span className="block text-muted">{m.downloads.toLocaleString()} 다운로드{m.gated?' · 로그인 필요':''}</span></button>)}{searched&&!results.length&&<p className="text-xs text-muted">검색 결과 없음</p>}</div>
   <div className="space-y-2">{detail&&<><h3 className="text-xs font-semibold break-all">{detail.repo}</h3>{detail.options.map(o=><div key={o.name} className="rounded-lg border border-divider p-2 text-xs"><div className="break-all">{o.name}</div><div className="flex items-center justify-between gap-2"><span className="text-muted">{size(o.size)} · {o.files.length}개 파일</span><Button disabled={busy||jobRunning} onClick={()=>{if(window.confirm(o.name+' '+size(o.size)+' 다운로드를 시작할까요?'))void run(()=>api('/download',{repo:detail.repo,revision:detail.revision,file:o.name,directory:directory.trim()||undefined,confirm:true}))}}>다운로드</Button></div></div>)}{!detail.options.length&&<p className="text-xs text-muted">실행 가능한 GGUF 파일이 없습니다.</p>}</>}</div></div>
  </Card>}
  {view==='local'&&<>
  <Card className="space-y-3">
   <h2 className="text-sm font-semibold">Windows 로컬 실행기 설치</h2>
   <p className="text-xs text-muted">추론은 실행기가 담당하고 에이전트는 순정 Pi로 동작합니다. API 키는 필요하지 않습니다.</p>
   <div className="grid gap-2 sm:grid-cols-3">{[['llama','llama.cpp','하드디스크 GGUF 직접 실행'],['ollama','Ollama','모델 서버 연결'],['lmstudio','LM Studio','GUI 모델 서버 연결']].map(([id,name,note])=><div key={id} className="rounded-xl border border-divider p-3 space-y-2"><strong className="text-xs">{name}</strong><p className="text-xs text-muted">{note}</p>{id==='llama'&&state?.engine&&<p className="text-xs text-emerald-700 break-all">설치 확인: {state.engine}</p>}<Button disabled={busy||jobRunning||state?.platform!=='win32'} onClick={()=>{if(window.confirm(name+' 공식 WinGet 패키지를 설치할까요?'))void run(()=>api('/install',{engine:id,confirm:true}))}}>설치</Button></div>)}</div>
   {state&&state.platform!=='win32'&&<p className="text-xs text-muted">자동 설치 및 파일 선택기는 Windows 전용입니다.</p>}
  </Card>
  <Card className="space-y-3"><h2 className="text-sm font-semibold">하드디스크 모델 · 다운로드한 모델</h2><p className="text-xs text-muted break-all">저장 위치: {state?.directory||'확인 중'} · 기존 GGUF는 복사하지 않고 참조합니다.</p>
   <div className="flex flex-wrap gap-2"><TextInput className="flex-1 min-w-48" value={path} onChange={e=>setPath(e.target.value)} placeholder="D:\models\model.gguf"/><Button disabled={busy||state?.platform!=='win32'} onClick={()=>void run(async()=>{const v=await api<{path:string}>('/pick',{});if(v.path)setPath(v.path)})}>파일 선택</Button><Button disabled={busy||!path.trim()} onClick={()=>void run(async()=>{await api('/import',{path:path.trim()});setPath('')})}>모델 추가</Button></div>
   <div className="grid grid-cols-2 gap-2 sm:grid-cols-4"><label className="text-xs">컨텍스트<TextInput type="number" value={context} onChange={e=>setContext(e.target.value)}/></label><label className="text-xs">최대 출력<TextInput type="number" value={maxTokens} onChange={e=>setMaxTokens(e.target.value)}/></label><label className="text-xs">GPU 레이어<TextInput type="number" min="0" max="999" value={gpu} onChange={e=>setGpu(e.target.value)}/></label><label className="text-xs flex items-center gap-2"><input type="checkbox" checked={reasoning} onChange={e=>setReasoning(e.target.checked)}/>추론 모델</label></div>
   <p className="text-xs text-muted">GPU 레이어 0은 CPU 실행, 99는 가능한 모델 레이어의 GPU 오프로딩입니다. 모델의 도구 호출 호환성은 별도입니다.</p>
   {state?.library.map(m=><div key={m.id} className="flex flex-wrap items-center gap-2 rounded-lg border border-divider p-3"><div className="min-w-0 flex-1 text-xs"><strong>{m.name}</strong><p className="break-all text-muted">{m.path} · {size(m.size)}</p></div><Button disabled={busy||!state?.engine||runtime?.status==='starting'||runtime?.status==='running'||runtime?.status==='stopping'} onClick={()=>{if(window.confirm(m.name+' 실행을 시작할까요?'))void run(()=>api('/load',{id:m.id,confirm:true,...options()}))}}>실행</Button></div>)}
   {!state?.library.length&&<p className="text-xs text-muted">등록된 GGUF가 없습니다. 파일을 선택하거나 허깅페이스 탐색에서 다운로드하세요.</p>}
   {runtime&&<div className="rounded-lg border border-divider p-3 text-xs space-y-2"><strong>관리 실행기: {runtime.status} {runtime.model}</strong><div className="flex gap-3">{['running','starting','stopping'].includes(runtime.status)&&<Button disabled={busy||runtime.status==='stopping'} onClick={()=>void run(()=>api('/stop',{}))}>중지</Button>}{runtime.status==='running'&&runtime.provider&&<a className="text-brand underline" href={'#/chat?provider='+encodeURIComponent(runtime.provider)+'&model='+encodeURIComponent(runtime.model||'')}>대화 시작</a>}</div>{runtime.log&&<details><summary>실행 로그</summary><pre className="max-h-40 overflow-auto whitespace-pre-wrap">{runtime.log}</pre></details>}</div>}
  </Card>
  <Card className="space-y-3"><h2 className="text-sm font-semibold">이미 실행 중인 로컬 서버 자동 검색</h2><Button disabled={busy} onClick={()=>void run(async()=>setServers(await api<Server[]>('/discover')))}>로컬 서버 찾기</Button>
   {servers.map(s=><div key={s.engine} className="rounded-lg border border-divider p-3 text-xs"><strong>{s.engine} · {s.online?'연결됨':'실행 중 아님'}</strong><p className="text-muted">{s.baseUrl}</p>{s.models.map(model=><div key={model} className="flex justify-between items-center gap-2 py-1"><span className="break-all">{model}</span><Button disabled={busy} onClick={()=>void run(async()=>{setConnected(await api<{provider:string;model:string}>('/connect',{engine:s.engine,model,...options()}));refresh('/api/providers','/api/agents')})}>Pi 연결</Button></div>)}</div>)}
   {connected&&<a className="text-brand text-xs underline" href={'#/chat?provider='+encodeURIComponent(connected.provider)+'&model='+encodeURIComponent(connected.model)}>연결한 모델로 대화 시작</a>}
  </Card></>}
  {state?.jobs.length? <Card className="space-y-2"><h2 className="text-sm font-semibold">설치 · 다운로드 · 실행 상태</h2>{state.jobs.map(j=><div key={j.id} className="rounded-lg border border-divider p-2 text-xs"><div className="flex justify-between gap-2"><strong>{j.kind} · {j.status}</strong>{j.kind==='download'&&j.status==='running'&&<Button disabled={busy} onClick={()=>void run(()=>api('/cancel',{id:j.id}))}>취소</Button>}</div>{j.total>0&&<progress className="w-full" value={j.progress} max={j.total}/>}<p className="whitespace-pre-wrap break-all max-h-32 overflow-auto text-muted">{j.message}</p>{j.progress>0&&<span>{size(j.progress)} / {size(j.total)}</span>}</div>)}</Card>:null}
 </div>
}
