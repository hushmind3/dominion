import {useEffect,useRef,useState} from 'react'
import {tx} from '../i18n/uiExtra'

type Flight={id:string;pollToken:string;expiresAt:number}
type StartReply={id?:string;poll_token?:string;expires_in?:number;error?:string}
type PollReply={status?:'waiting'|'done';token?:string;error?:string}
const storageKey='dominion_cloud_email_flight'
const safeToken=(text:unknown):text is string=>typeof text==='string'&&/^[A-Za-z0-9_-]{43}$/.test(text)
function savedFlight():Flight|null {
 try {
  const raw=sessionStorage.getItem(storageKey)
  if(!raw)return null
  const value=JSON.parse(raw) as Partial<Flight>
  if(!safeToken(value.id)||!safeToken(value.pollToken)||!Number.isSafeInteger(value.expiresAt)||Number(value.expiresAt)<=Date.now()){
   sessionStorage.removeItem(storageKey)
   return null
  }
  return value as Flight
 }catch{return null}
}
export function CloudEmailLogin({cloudUrl,onSuccess}:{cloudUrl:string;onSuccess:(token:string)=>Promise<void>}) {
 const [email,setEmail]=useState('')
 const [flight,setFlight]=useState<Flight|null>(savedFlight)
 const [busy,setBusy]=useState(false)
 const [message,setMessage]=useState(flight?tx('cloudemail.finish.confirming.in.the.verification.email.8277ab') :'')
 const claiming=useRef(false)
 async function requestEmail(){
  if(busy||flight)return
  setBusy(true);setMessage('')
  try{
   const response=await fetch(cloudUrl+'/v1/auth/email/start',{
    method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({email:email.trim()})
   })
   const data=await response.json().catch(()=>({})) as StartReply
   if(!response.ok)throw Error(data.error||tx('cloudemail.could.not.send.the.verification.email.1fcce5'))
   if(!safeToken(data.id)||!safeToken(data.poll_token))throw Error(tx('cloudemail.the.sign.in.server.response.was.f2bce9'))
   const next={id:data.id,pollToken:data.poll_token,expiresAt:Date.now()+Math.min(Math.max(Number(data.expires_in)||600,30),600)*1000}
   sessionStorage.setItem(storageKey,JSON.stringify(next))
   setFlight(next);setMessage(tx('cloudemail.verification.email.sent.click.the.confirmation.45e8a8'))
  }catch(e){setMessage((e as Error).message)}finally{setBusy(false)}
 }
 function reset(){
  sessionStorage.removeItem(storageKey)
  setFlight(null);claiming.current=false;setMessage('')
 }
 useEffect(()=>{
  if(!flight)return
  let active=true
  let timer:ReturnType<typeof setTimeout>|undefined
  const poll=async()=>{
   if(!active||claiming.current)return
   if(Date.now()>flight.expiresAt){reset();setMessage(tx('cloudemail.the.verification.window.expired.request.a.489bae'));return}
   try{
    const response=await fetch(cloudUrl+'/v1/auth/email/status',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({id:flight.id,poll_token:flight.pollToken})})
    const data=await response.json().catch(()=>({})) as PollReply
    if(!active)return
    if(!response.ok)throw Error(data.error||tx('cloudemail.could.not.fetch.the.verification.status.abcb00'))
    if(data.status==='done'&&data.token){
     claiming.current=true
     // The parent persists the session before clearing the login flight.
     await onSuccess(data.token)
     if(active)reset()
     return
    }
   }catch(error){
    if(!active)return
    // A temporary network error may occur while the user is switching tabs.
    // Retain the secret poll credential and retry until the expiry deadline.
    setMessage(tx('cloudemail.checking.verification.status.v0.453677', {v0: (error as Error).message}))
   }
   if(active)timer=setTimeout(()=>void poll(),2500)
  }
  void poll()
  return()=>{active=false;if(timer)clearTimeout(timer)}
 },[flight,cloudUrl,onSuccess])
 return <div className="w-full space-y-2 border-t border-divider pt-3">
  <label htmlFor="dominion-email-login" className="block text-ui-xs font-semibold">{tx('cloudemail.sign.in.with.email.951cb0')}</label>
  <form onSubmit={event=>{event.preventDefault();void requestEmail()}} className="flex gap-2">
   <input id="dominion-email-login" type="email" autoComplete="email" required disabled={busy||Boolean(flight)}
    value={email} onChange={event=>setEmail(event.target.value)} placeholder={tx('cloudemail.email.address.e5ea27')}
    className="min-w-0 flex-1 rounded-lg border border-divider px-3 py-2 text-ui-xs"/>
   <button type="submit" disabled={busy||Boolean(flight)} className="rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white disabled:opacity-60">
    {busy?tx('cloudemail.sending.8321f5'):flight?tx('cloudemail.waiting.for.confirmation.2f832e'):tx('cloudemail.send.verification.email.7a6a0d')}
   </button>
  </form>
  {flight&&<button type="button" className="text-ui-xs underline" onClick={reset}>{tx('cloudemail.try.a.different.email.930773')}</button>}
  {message&&<p role="status" className="text-ui-xs text-muted">{message}</p>}
  <p className="text-ui-tiny text-muted">{tx('cloudemail.clicking.the.confirmation.button.in.the.1f3d76')}</p>
 </div>
}
