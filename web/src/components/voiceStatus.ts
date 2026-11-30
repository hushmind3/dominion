import {useSyncExternalStore} from 'react'
import {apiFetch} from '../api'
import {cachedAsync} from './cachedAsync'

export type VoiceEngineStatus={
 whisper?:{available?:boolean;languages?:string[];language?:string}
 piper?:{available?:boolean}
}

/** One status cache, timer and focus listener across every chat/TTS control. */
export const loadVoiceEngineStatus=cachedAsync(async():Promise<VoiceEngineStatus>=>{
 const response=await apiFetch('/api/voice/status')
 if(!response.ok)throw new Error('Voice status HTTP '+response.status)
 return response.json() as Promise<VoiceEngineStatus>
},30_000)

let snapshot:VoiceEngineStatus|null=null
let revision=0
let lastForcedAt=0
let timer:ReturnType<typeof setInterval>|null=null
const listeners=new Set<()=>void>()

function publish(value:VoiceEngineStatus|null){
 if(JSON.stringify(snapshot)===JSON.stringify(value))return
 snapshot=value
 for(const listener of listeners)listener()
}

/** Invalidation is explicit so installing a model never keeps a stale status
 * merely because the previous successful probe is inside the TTL. */
export async function refreshVoiceEngineStatus(force=false):Promise<void>{
 if(force)loadVoiceEngineStatus.invalidate()
 const ticket=force?++revision:revision
 try{
  const value=await loadVoiceEngineStatus()
  if(ticket===revision)publish(value)
 }catch{
  if(ticket===revision)publish(null)
 }
}

const onFocus=()=>{
 if(typeof document!=='undefined'&&document.visibilityState==='hidden')return
 const now=Date.now()
 if(now-lastForcedAt<5000)return
 lastForcedAt=now
 void refreshVoiceEngineStatus(true)
}

export function subscribeVoiceEngineStatus(listener:()=>void):()=>void{
 listeners.add(listener)
 if(listeners.size===1){
  void refreshVoiceEngineStatus()
  timer=window.setInterval(()=>void refreshVoiceEngineStatus(),30_000)
  window.addEventListener('focus',onFocus)
  document.addEventListener('visibilitychange',onFocus)
 }
 return()=>{
  listeners.delete(listener)
  if(!listeners.size){
   if(timer!==null){window.clearInterval(timer);timer=null}
   window.removeEventListener('focus',onFocus)
   document.removeEventListener('visibilitychange',onFocus)
  }
 }
}

const getSnapshot=()=>snapshot
const getServerSnapshot=()=>null

export function useVoiceEngineStatus(){
 return useSyncExternalStore(subscribeVoiceEngineStatus,getSnapshot,getServerSnapshot)
}
