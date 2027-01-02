import {useEffect,useState} from 'react'
import {Download,ExternalLink,RefreshCw} from 'lucide-react'
import {Button} from './Primitives'
import {Panel,Subheading,useRemote} from './UI'
import {get,post} from '../api'

type VersionInfo={supported:boolean;available:boolean;local?:string;remote?:string;running?:string;reason?:string}
type Job={id:string;kind:string;status:string;error?:string;logs?:string[]}
type ReleaseAsset={name:string;url:string;size?:number;platform?:string}
type ReleaseInfo={current?:string;latest?:string;tag?:string;available?:boolean;url?:string;asset?:ReleaseAsset|null;assets?:ReleaseAsset[];error?:string;checkedAt?:string}

/** Release check for the installed app plus the source-rebuild flow for macOS
 * developer installs. The public GitHub release is the single source of truth. */
export function AppUpdatePanel(){
  const release=useRemote<ReleaseInfo>('/api/app-update',{})
  const version=useRemote<VersionInfo>('/api/dev/update',{supported:false,available:false})
  const [jobId,setJobId]=useState('')
  const [busy,setBusy]=useState(false)
  const [message,setMessage]=useState('')
  const [error,setError]=useState('')
  useEffect(()=>{
    if(!jobId)return
    let attempts=0,closed=false
    const handle=setInterval(()=>{
      void get<Job>('/api/dev/jobs/'+jobId).then(job=>{
        if(closed)return
        attempts=0
        if(job.status==='completed'){
          clearInterval(handle)
          setBusy(false)
          setMessage('업데이트가 빌드되었습니다. 엔진이 자동으로 재시작됩니다.')
          void version.reload()
        }else if(job.status==='failed'){
          clearInterval(handle)
          setBusy(false)
          setError(job.error||'업데이트를 완료하지 못했습니다.')
        }
      }).catch(()=>{
        if(closed)return
        if(++attempts>90){
          clearInterval(handle);setBusy(false)
          setError('업데이트 상태를 확인하지 못했습니다. 서버 연결을 다시 확인하세요.')
        }else setMessage('업데이트 또는 엔진 재시작 진행 중입니다.')
      })
    },1500)
    return()=>{closed=true;clearInterval(handle)}
  },[jobId])
  const apply=async()=>{
    if(busy||!version.value.supported)return
    if(!window.confirm('DOMINION을 업데이트하고 엔진을 재시작합니다. 실행 중인 작업을 마친 뒤 진행하시겠습니까?'))return
    setBusy(true);setError('');setMessage('새 버전을 준비하는 중입니다.')
    try{
      const result=await post<{id:string}>('/api/dev/update',{})
      setJobId(result.id)
    }catch(e){setBusy(false);setMessage('');setError((e as Error).message)}
  }
  const refreshing=release.loading||busy
  return <Panel className="min-w-0 p-5">
    <Subheading title="업데이트" extra={
      <Button type="button" size="sm" variant="ghost" disabled={refreshing} onClick={()=>{void release.reload();if(version.value.supported)void version.reload()}}>
        <RefreshCw size={14} className={refreshing?'animate-spin':''}/> 확인
      </Button>
    }/>
    <p className="text-ui-xs leading-5 text-muted-strong">최신 릴리즈를 확인하고 이 기기에 맞는 설치 파일을 받습니다.</p>
    <div className="mt-3 grid gap-1.5 text-ui-tiny text-muted">
      {release.error&&<span role="alert" className="text-rose-700">{release.error}</span>}
      {release.value.current&&<span>현재 버전 · v{release.value.current}</span>}
      {release.value.latest&&<span>최신 릴리즈 · v{release.value.latest}</span>}
      {release.value.available&&<strong className="text-emerald-700">새 버전 v{release.value.latest}이 있습니다.</strong>}
      {!release.loading&&!release.value.error&&release.value.current&&release.value.latest&&!release.value.available&&<span>현재 최신 버전입니다.</span>}
      {release.loading&&<span>최신 버전 확인 중…</span>}
    </div>
    {release.value.available&&<div className="mt-3 flex flex-wrap gap-2">
      {release.value.asset
        ?<a className="inline-flex items-center gap-2 rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white hover:bg-brand-hover" href={release.value.asset.url} target="_blank" rel="noreferrer">
          <Download size={14}/> 설치 파일 받기 · {release.value.asset.name}
        </a>
        :release.value.url&&<a className="inline-flex items-center gap-2 rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white hover:bg-brand-hover" href={release.value.url} target="_blank" rel="noreferrer">
          <ExternalLink size={14}/> 릴리즈 페이지 열기
        </a>}
    </div>}
    {version.value.supported&&<>
      <div className="my-4 border-t border-divider-soft"/>
      <p className="text-ui-xs leading-5 text-muted-strong">소스 설치 업데이트는 최신 소스를 받아 다시 빌드하고 엔진을 재시작합니다.</p>
      <div className="mt-3 grid gap-1.5 text-ui-tiny text-muted">
        {version.value.running&&<span>실행 엔진 · {version.value.running.slice(0,12)}</span>}
        {version.value.local&&<span>소스 버전 · {version.value.local.slice(0,12)}</span>}
        {version.value.running&&version.value.local&&version.value.running!==version.value.local&&<strong className="text-brand-warm">업데이트된 소스를 실행하려면 재빌드가 필요합니다.</strong>}
        {version.value.remote&&<span>최신 소스 · {version.value.remote.slice(0,12)}</span>}
        {version.value.reason&&<span className="text-brand-warm">{version.value.reason}</span>}
        {version.value.available&&<strong className="text-emerald-700">설치할 새 소스가 있습니다.</strong>}
        {!version.value.available&&!version.value.reason&&<span>현재 소스가 최신입니다.</span>}
        {message&&<span role="status" className="text-ink-muted">{message}</span>}
        {error&&<span role="alert" className="text-rose-700">{error}</span>}
      </div>
      <Button type="button" variant="secondary" className="mt-3" disabled={busy} onClick={()=>void apply()}>
        <Download size={15}/> {busy?'업데이트 처리 중':version.value.available?'소스 업데이트 및 재시작':'소스 재빌드 및 재시작'}
      </Button>
    </>}
  </Panel>
}
