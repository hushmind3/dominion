import {useEffect,useState} from 'react'
import {Button} from '../components/Primitives'
import {piNativeUrl} from '../pi-web'
import {piRequest,defaultCwd,modelsFor} from './pi/client'
const piApi=piRequest<any>
import {PiWebTools} from './PiWebTools'
type Row=Record<string,any>
const label='block text-xs font-semibold text-ink-tone mb-1'
const field='w-full rounded-lg border border-divider bg-surface px-3 py-2 text-sm'
const panel='rounded-xl border border-divider bg-surface p-4 space-y-3'
export function PiWebSettings({page,onOpen,workspace}:{page:string;workspace?:string;onOpen:(id:string)=>void}){
 const [data,setData]=useState<Row>({}),[error,setError]=useState(''),[busy,setBusy]=useState(false),[provider,setProvider]=useState(''),[key,setKey]=useState(''),[source,setSource]=useState(''),[cwd,setCwd]=useState(''),[parallel,setParallel]=useState(8)
 const piWorkspace=()=>workspace?Promise.resolve(workspace):defaultCwd()
 const read=async()=>{
  if(page==='models'||page==='connections'){const [auth,models]=await Promise.all([piApi('/api/auth/providers'),piWorkspace().then(modelsFor)]);if(page==='connections'){const dir=await piWorkspace();setCwd(dir);setData({auth,models,plugins:await piApi('/api/plugins?cwd='+encodeURIComponent(dir))})}else setData({auth,models})}
  else if(page==='agents'){const d=await piApi('/api/subagents/settings');setParallel(d.maxConcurrent);setData(d)}
  else if(page==='extensions'){const dir=cwd||await piWorkspace();setCwd(dir);setData({plugins:await piApi('/api/plugins?cwd='+encodeURIComponent(dir))})}
  else if(page==='memory'){const dir=await piWorkspace();setCwd(dir);setData(await piApi('/api/plugins?cwd='+encodeURIComponent(dir)))}
  else setData(await piApi('/api/agent/running'))
 }
 const act=async(fn:()=>Promise<unknown>)=>{if(busy)return;setBusy(true);setError('');try{await fn();await read()}catch(e){setError(e instanceof Error?e.message:String(e))}finally{setBusy(false)}}
 useEffect(()=>{let active=true;setError('');setData({});read().catch(e=>{if(active)setError(String(e.message||e))});return()=>{active=false}},[page,workspace])
 const native=<a className="text-brand underline text-xs" href={piNativeUrl} target="_blank" rel="noreferrer">Pi 원본 관리 화면 열기 (같은 로컬 프로필)</a>
 return <div className="p-5 space-y-4 text-sm">
  <div className="flex flex-wrap items-center gap-3"><strong>순정 Pi Web 설정</strong><Button disabled={busy} onClick={()=>void act(async()=>{})}>새로고침</Button>{native}</div>
  {error&&<div role="alert" className="rounded-lg bg-rose-50 p-3 text-rose-700">{error}</div>}
  {(page==='models'||page==='connections')&&<><section className={panel}><h3 className="font-semibold">Pi 공급자 / API 키</h3><select aria-label="공급자" className={field} value={provider} onChange={e=>setProvider(e.target.value)}><option value="">공급자 선택</option>{(data.auth?.apiKeyProviders||[]).filter((p:Row)=>p.id!=='llama.cpp').map((p:Row)=><option key={p.id} value={p.id}>{p.displayName} · {p.configured?'연결됨':'미연결'}</option>)}</select><label className={label}>API 키<input className={field} type="password" autoComplete="off" value={key} onChange={e=>setKey(e.target.value)}/></label><Button disabled={busy||!provider||!key} onClick={()=>void act(async()=>{await piApi('/api/auth/api-key/'+encodeURIComponent(provider),'POST',{apiKey:key});setKey('')})}>연결</Button><Button disabled={busy||!provider} variant="ghost" onClick={()=>{if(confirm('선택한 공급자의 저장된 키를 제거할까요?'))void act(()=>piApi('/api/auth/api-key/'+encodeURIComponent(provider),'DELETE'))}}>키 제거</Button></section><section className={panel}><h3 className="font-semibold">OAuth 및 사용자 정의 공급자</h3>{(data.auth?.oauthProviders||[]).map((p:Row)=><div key={p.id} className="flex justify-between"><span>{p.name}</span><span>{p.loggedIn?'연결됨':'미연결'}</span></div>)}<p>OAuth 로그인·사용자 정의 서버 설정은 원본 관리 화면에서 처리합니다.</p>{native}</section><section className={panel}><h3 className="font-semibold">사용 가능한 모델</h3>{(data.models?.modelList||[]).map((m:Row)=><div key={m.provider+':'+m.id}>{m.providerName||m.provider} · {m.name||m.id}</div>)}</section></>}
  {page==='agents'&&<section className={panel}><h3 className="font-semibold">Pi 내장 병렬 에이전트</h3><label className={label}>최대 병렬 실행 수<input className={field} type="number" min={1} max={32} value={parallel} onChange={e=>setParallel(Number(e.target.value))}/></label><Button disabled={busy||!Number.isInteger(parallel)||parallel<1||parallel>32} onClick={()=>void act(()=>piApi('/api/subagents/settings','PUT',{enabled:true,maxConcurrent:parallel}))}>저장 및 활성화</Button><Button disabled={busy} variant="ghost" onClick={()=>void act(()=>piApi('/api/subagents/settings','PUT',{enabled:false}))}>비활성화</Button><p>현재: {data.enabled===true?'활성':data.enabled===false?'비활성':'조회 중'} · {data.maxConcurrent||'—'}</p><p>프로필 및 독립 에이전트 세션 관리는 원본 화면의 Agents 설정을 사용합니다.</p>{native}</section>}
  {(page==='extensions'||page==='connections')&&<><section className={panel}><h3 className="font-semibold">Pi 원본 패키지 관리자</h3><input className={field} value={source} onChange={e=>setSource(e.target.value)} placeholder="npm:패키지@버전 또는 git:github.com/owner/repo@커밋"/><Button disabled={busy||!cwd||!source.trim()} onClick={()=>{if(confirm('검토한 Pi 패키지를 설치할까요?'))void act(async()=>{await piApi('/api/plugins','POST',{action:'install',source:source.trim(),scope:'global',cwd});setSource('')})}}>설치</Button>{(data.plugins?.packages||[]).map((p:Row)=><div className="flex flex-wrap items-center justify-between gap-2" key={p.scope+':'+p.source}><span className="break-all">{p.source}</span><Button disabled={busy} variant="ghost" onClick={()=>{if(confirm('선택 패키지를 제거할까요?'))void act(()=>piApi('/api/plugins','POST',{action:'remove',source:p.source,scope:p.scope,cwd}))}}>제거</Button></div>)}</section></>}
  {(page==='extensions'||page==='connections')&&<PiWebTools section="extensions" workspace={workspace}/>}
  {(page==='settings'||page==='capabilities')&&<PiWebTools section="general" workspace={workspace}/>}
  {page==='memory'&&<section className={panel}><h3 className="font-semibold">Pi 장기 기억</h3>{(data.packages||[]).filter((p:Row)=>String(p.source).includes('openpi-memory')).map((p:Row)=><div key={p.source}>{p.source}</div>)}<p>장기 기억 확장은 현재 검증 대상입니다. 기존에 설치한 패키지는 보존하며 새 기본 프로필에는 자동 설치하지 않습니다.</p>{native}</section>}
  {!['models','connections','agents','extensions','memory','settings','capabilities'].includes(page)&&<section className={panel}><h3 className="font-semibold">실행 중인 Pi 세션</h3>{(data.runningSessionIds||[]).map((id:string)=><Button key={id} onClick={()=>onOpen(id)}>{id}</Button>)}<p>예약 확장은 검증 후 선택적으로 설치합니다. 기본 런타임은 Pi 내장 기능만 사용합니다.</p>{native}</section>}
 </div>
}
export function PiWebCollaboration({onOpen,onBack,onSettings}:{onOpen:(id:string)=>void;onBack:()=>void;onSettings:()=>void}){
 const [rows,setRows]=useState<Row[]>([]),[error,setError]=useState('')
 useEffect(()=>{let live=true;const load=()=>piApi('/api/sessions?summary=1').then(d=>{if(live){setRows(d.sessions);setError('')}}).catch(e=>{if(live)setError(String(e.message||e))});void load();const timer=setInterval(()=>void load(),5000);return()=>{live=false;clearInterval(timer)}},[])
 return <div className="p-5 space-y-4"><div className="flex gap-3"><Button onClick={onBack}>대화</Button><Button onClick={onSettings}>설정</Button><a className="text-brand underline" href={piNativeUrl} target="_blank" rel="noreferrer">Pi 원본 협업 화면</a></div><h2 className="font-semibold">Pi 세션 및 하위 에이전트</h2>{error&&<p role="alert">{error}</p>}{rows.filter(s=>s.relation?.kind==='subagent'||s.relation?.kind==='side').map(s=><div className={panel} key={s.id}><Button onClick={()=>onOpen(s.id)}>{s.name||s.firstMessage||s.id}</Button><span className="ml-3 text-xs">{s.relation?.status||s.relation?.kind}</span></div>)}<p className="text-xs text-muted">부모 대화에서 Pi 내장 Agent 도구로 병렬 작업을 요청합니다. 별도 DOMINION 그룹 엔진은 사용하지 않습니다.</p></div>
}
