import {useEffect,useState} from 'react'
import {Button,TextInput,SelectInput,Card} from '../components/Primitives'
import {Notice,refresh} from '../components/UI'
import {piApi,piWorkspace} from '../pi-web'

type Scope='global'|'project'
type PackageRow={source:string;scope:Scope;canCheckForUpdates:boolean;filtered:boolean;disabled:boolean;packageName?:string;version?:string;description?:string;status:string;counts:Record<string,number>;resources:{name:string;kind:string;path?:string}[]}
type Overview={packages:PackageRow[];standaloneExtensions:unknown[];diagnostics:unknown[];projectResourcesLoaded:boolean}
export function PiPackages(){
 const [cwd,setCwd]=useState(''),[data,setData]=useState<Overview>(),[source,setSource]=useState(''),[scope,setScope]=useState<Scope>('global'),[busy,setBusy]=useState(false),[error,setError]=useState(''),[query,setQuery]=useState('')
 const load=async(dir:string)=>setData(await piApi('/api/plugins?cwd='+encodeURIComponent(dir)))
 useEffect(()=>{let live=true;void piWorkspace().then(async dir=>{if(live){setCwd(dir);await load(dir)}}).catch(e=>{if(live)setError(e.message)});return()=>{live=false}},[])
 const action=async(kind:'install'|'remove'|'update'|'enable'|'disable',src:string,where:Scope)=>{
  if(busy||!cwd||!src.trim())return
  if(['install','remove','update'].includes(kind)&&!confirm(kind+' · '+src+'\nPi의 실제 패키지 설정을 변경합니다. 신뢰하는 소스인지 확인하세요.'))return
  setBusy(true);setError('')
  try{const bulk=kind==='disable'||kind==='enable';const d=await piApi('/api/plugins','POST',{cwd,action:kind,...(bulk?{packages:[{source:src,scope:where}]}:{source:src,scope:where})});setData(d);const failure=d.results?.find((x:{error?:string})=>x.error);if(failure)throw Error(failure.error);if(kind==='install')setSource('');refresh('/api/providers','/api/agents')}catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 const rows=data?.packages.filter(p=>(p.source+' '+(p.packageName||'')+' '+(p.description||'')).toLowerCase().includes(query.toLowerCase()))||[]
 return <div className="space-y-4">
 <Card className="space-y-3"><h2 className="font-semibold">Pi 확장 패키지</h2><p className="text-xs text-muted">공식 Pi 패키지 관리자를 사용합니다. npm:패키지명 또는 git:저장소 주소를 입력하세요.</p>
 <div className="flex flex-wrap gap-2"><TextInput aria-label="Pi 패키지 소스" value={source} onChange={e=>setSource(e.target.value)} placeholder="npm:package 또는 git:https://..." className="min-w-48 flex-1"/><SelectInput aria-label="패키지 범위" value={scope} onChange={e=>setScope(e.target.value as Scope)}><option value="global">사용자</option><option value="project">프로젝트</option></SelectInput><Button variant="primary" disabled={busy||!source.trim()||!cwd} onClick={()=>void action('install',source.trim(),scope)}>설치</Button></div>
 <Notice message={error}/><div className="flex gap-2"><TextInput aria-label="설치된 패키지 검색" placeholder="설치된 패키지 검색" value={query} onChange={e=>setQuery(e.target.value)}/><Button disabled={busy||!cwd} onClick={()=>void load(cwd).catch(e=>setError(e.message))}>새로고침</Button></div>
 {!data?<p>원본 패키지 조회 중</p>:rows.length===0?<p>검색 조건에 맞는 패키지가 없습니다.</p>:rows.map(p=><article className="space-y-2 rounded-xl border border-divider p-3" key={p.scope+':'+p.source}><strong>{p.packageName||p.source}</strong><p className="break-all text-xs text-muted">{p.source} · {p.version||'버전 미표시'} · {p.scope} · {p.status}</p><p className="text-sm">{p.description}</p><p className="text-xs">{Object.entries(p.counts).map(([key,value])=>key+': '+value).join(' · ')}</p><div className="flex flex-wrap gap-2"><Button disabled={busy||(!p.disabled&&p.filtered)} onClick={()=>void action(p.disabled?'enable':'disable',p.source,p.scope)}>{p.disabled?'활성화':'비활성화'}</Button><Button disabled={busy||!p.canCheckForUpdates} onClick={()=>void action('update',p.source,p.scope)}>업데이트</Button><Button variant="danger" disabled={busy} onClick={()=>void action('remove',p.source,p.scope)}>제거</Button></div><details><summary className="text-xs">패키지 리소스</summary><pre className="max-h-64 overflow-auto text-xs whitespace-pre-wrap break-all">{JSON.stringify(p.resources,null,2)}</pre></details></article>)}
 {data&&<details><summary>독립 확장 및 진단</summary><pre className="max-h-64 overflow-auto whitespace-pre-wrap text-xs">{JSON.stringify({extensions:data.standaloneExtensions,diagnostics:data.diagnostics},null,2)}</pre></details>}
 </Card></div>
}
