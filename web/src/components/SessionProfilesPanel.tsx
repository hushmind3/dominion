import {useState} from 'react'
import {KeyRound,RefreshCw} from 'lucide-react'
import {post} from '../api'
import {Button} from './Primitives'
import {useRemote} from './UI'
import {tx,type UiExtraKey} from '../i18n/uiExtra'

// Auth session profiles. Once a person signs in (including 2FA), the agent
// works with that session. Passwords and cookies are never shown to the model.
// This panel only shows status and what the person needs to do; creation
// happens in chat.

type SessionProfile={
 id:string;label:string;origin:string
 state:'needs_login'|'active'|'handoff_waiting'|'expired'|'blocked'
 last_block:{message_ko:string}|null
 handoff:{reason:string;deadline:number}|null
}

const STATE_LABELS:Record<SessionProfile['state'],{label:UiExtraKey;tone:string}>={
 needs_login:{label:'sessprof.login.required.1a283d',tone:'bg-status-warning-surface text-status-warning-ink'},
 active:{label:'sessprof.in.use.2394e1',tone:'bg-status-success-surface text-status-success'},
 handoff_waiting:{label:'sessprof.waiting.for.verification.37dd67',tone:'bg-status-warning-surface text-status-warning-ink'},
 expired:{label:'sessprof.expired.a406de',tone:'bg-status-danger-surface text-status-danger'},
 blocked:{label:'sessprof.blocked.by.site.6cfd3d',tone:'bg-status-danger-surface text-status-danger'},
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
   <strong className="text-ink">{tx('sessprof.authentication.sessions.d66dde')}</strong>
   <span>{tx('sessprof.none.create.one.in.chat.after.5bf36a')}</span>
   <span className="ml-auto">
    <Button variant="ghost" size="sm" type="button"
     onClick={()=>void remote.reload()}>
     <RefreshCw size={13}/>{tx('sessprof.refresh.deb94a')}</Button>
   </span>
  </section>
 }

 return <section className="mt-4 rounded-xl border border-divider bg-white px-4 py-3">
  <div className="mb-2 flex flex-wrap items-center gap-2">
   <KeyRound size={16} className="text-muted"/>
   <h2 className="text-ui-sm font-bold">{tx('sessprof.authentication.sessions.d66dde')}</h2>
   <span className="ml-auto">
    <Button variant="ghost" size="sm" type="button"
     onClick={()=>void remote.reload()}>
     <RefreshCw size={13}/>{tx('sessprof.refresh.deb94a')}</Button>
   </span>
  </div>
  {error&&<p className="mb-2 text-ui-xs text-status-danger">{error}</p>}
  <ul className="divide-y divide-divider">
   {profiles.map(profile=>{
    const info=STATE_LABELS[profile.state]
    return <li key={profile.id} className="flex flex-wrap items-center gap-2 py-2 text-ui-xs">
     <strong className="text-ink">{profile.label}</strong>
     <span className="text-muted">{profile.origin}</span>
     <span className={`rounded px-1.5 py-0.5 text-ui-micro font-bold ${info.tone}`}>{tx(info.label)}</span>
     {profile.state==='handoff_waiting'&&profile.handoff&&
      <span className="text-status-warning-ink">{profile.handoff.reason}</span>}
     {profile.state==='blocked'&&profile.last_block&&
      <span className="text-status-danger">{profile.last_block.message_ko}</span>}
     <span className="ml-auto flex gap-1.5">
      {(profile.state==='needs_login'||profile.state==='expired'||profile.state==='blocked')&&
       <Button variant="ghost" size="sm" type="button" disabled={!!busy}
        onClick={()=>void act(profile,'activate')}>{tx('sessprof.sign.in.done.d7c8fc')}</Button>}
      {profile.state==='handoff_waiting'&&
       <Button variant="ghost" size="sm" type="button" disabled={!!busy}
        onClick={()=>void act(profile,'handoff/complete')}>{tx('sessprof.verification.done.1500ba')}</Button>}
      {profile.state!=='expired'&&
       <Button variant="ghost" size="sm" type="button" disabled={!!busy}
        onClick={()=>void act(profile,'revoke')}>{tx('sessprof.revoke.9ec829')}</Button>}
     </span>
    </li>
   })}
  </ul>
 </section>
}
