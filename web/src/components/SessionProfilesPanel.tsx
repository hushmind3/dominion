import {useState} from 'react'
import {KeyRound,RefreshCw} from 'lucide-react'
import {post} from '../api'
import {Button} from './Primitives'
import {useRemote} from './UI'

// 인증 세션 프로필. 사람이 한 번 로그인하면(2단계 인증 포함) 에이전트가
// 그 세션으로 작업한다. 비밀번호·쿠키는 모델에 보이지 않는다.
// 여기서는 상태와 사람이 해야 할 일만 보여준다. 만들기는 대화로 한다.

type SessionProfile={
 id:string;label:string;origin:string
 state:'needs_login'|'active'|'handoff_waiting'|'expired'|'blocked'
 last_block:{message_ko:string}|null
 handoff:{reason:string;deadline:number}|null
}

const STATE_LABELS:Record<SessionProfile['state'],{label:string;tone:string}>={
 needs_login:{label:'로그인 필요',tone:'bg-status-warning-surface text-status-warning-ink'},
 active:{label:'사용 중',tone:'bg-status-success-surface text-status-success'},
 handoff_waiting:{label:'인증 기다리는 중',tone:'bg-status-warning-surface text-status-warning-ink'},
 expired:{label:'만료됨',tone:'bg-status-danger-surface text-status-danger'},
 blocked:{label:'사이트가 막음',tone:'bg-status-danger-surface text-status-danger'},
}

export function SessionProfilesPanel(){
 const remote=useRemote<{profiles:SessionProfile[]}>('/api/session-profiles',{profiles:[]})
 const [busy,setBusy]=useState('')
 const [error,setError]=useState('')
 const profiles=remote.value.profiles||[]

 const act=async(profile:SessionProfile,path:string)=>{
  if(busy)return
  setBusy(profile.id);setError('')
  try{
   await post(`/api/session-profiles/${profile.id}/${path}`,{})
   void remote.reload()
  }catch(err){
   setError((err as Error).message)
  }finally{setBusy('')}
 }

 if(!remote.loading&&!profiles.length&&!error&&!remote.error){
  return <section className="mt-4 flex flex-wrap items-center gap-2 rounded-xl border border-divider bg-white px-4 py-2.5 text-ui-xs text-muted">
   <KeyRound size={15}/>
   <strong className="text-ink">인증 세션</strong>
   <span>없음 · 대화로 만들면 사람이 한 번 로그인한 뒤 에이전트가 그 세션으로 일합니다.</span>
   <span className="ml-auto">
    <Button variant="ghost" size="sm" type="button"
     onClick={()=>void remote.reload()}>
     <RefreshCw size={13}/>새로고침</Button>
   </span>
  </section>
 }

 return <section className="mt-4 rounded-xl border border-divider bg-white px-4 py-3">
  <div className="mb-2 flex flex-wrap items-center gap-2">
   <KeyRound size={16} className="text-muted"/>
   <h2 className="text-ui-sm font-bold">인증 세션</h2>
   <span className="ml-auto">
    <Button variant="ghost" size="sm" type="button"
     onClick={()=>void remote.reload()}>
     <RefreshCw size={13}/>새로고침</Button>
   </span>
  </div>
  {error&&<p className="mb-2 text-ui-xs text-status-danger">{error}</p>}
  <ul className="divide-y divide-divider">
   {profiles.map(profile=>{
    const info=STATE_LABELS[profile.state]
    return <li key={profile.id} className="flex flex-wrap items-center gap-2 py-2 text-ui-xs">
     <strong className="text-ink">{profile.label}</strong>
     <span className="text-muted">{profile.origin}</span>
     <span className={`rounded px-1.5 py-0.5 text-ui-micro font-bold ${info.tone}`}>{info.label}</span>
     {profile.state==='handoff_waiting'&&profile.handoff&&
      <span className="text-status-warning-ink">{profile.handoff.reason}</span>}
     {profile.state==='blocked'&&profile.last_block&&
      <span className="text-status-danger">{profile.last_block.message_ko}</span>}
     <span className="ml-auto flex gap-1.5">
      {(profile.state==='needs_login'||profile.state==='expired'||profile.state==='blocked')&&
       <Button variant="ghost" size="sm" type="button" disabled={!!busy}
        onClick={()=>void act(profile,'activate')}>로그인 완료</Button>}
      {profile.state==='handoff_waiting'&&
       <Button variant="ghost" size="sm" type="button" disabled={!!busy}
        onClick={()=>void act(profile,'handoff/complete')}>인증 완료</Button>}
      {profile.state!=='expired'&&
       <Button variant="ghost" size="sm" type="button" disabled={!!busy}
        onClick={()=>void act(profile,'revoke')}>해지</Button>}
     </span>
    </li>
   })}
  </ul>
 </section>
}
