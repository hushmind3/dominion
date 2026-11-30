import {apiFetch} from './api/transport'
import {SseFrameDecoder,sseSequence} from './sseFrames'
import type {BusChange} from './refreshEvents'

export type DominionEvent = BusChange & {seq?:number;[key:string]:unknown}
export type EventStreamCallbacks = {
 onConnected?:(reconnected:boolean)=>void
 onDisconnected?:()=>void
 onGap?:()=>void
}

/** Authenticated, durable SSE. Native EventSource cannot send the owner token
 * to a remotely hosted DOMINION engine; apiFetch applies that header safely.
 * Keep the reconnect cursor in memory, never in an URL containing credentials. */
export function subscribeDominionEvents(onEvent:(event:DominionEvent)=>void,callbacks:EventStreamCallbacks={}):()=>void {
 let closed=false
 let lastSeq=0
 let needsSnapshot=true
 let connected=false
 let failed=false
 let down=false
 let backoffMs=1000
 let active:AbortController|null=null
 let retry:number|null=null
 const markDown=()=>{
  if(!closed&&!down){down=true;callbacks.onDisconnected?.()}
 }
 const scheduleRetry=()=>{
  if(closed||retry!==null)return
  markDown()
  const delay=backoffMs
  backoffMs=Math.min(backoffMs*2,30_000)
  retry=window.setTimeout(()=>{retry=null;void connect()},delay)
 }
 const connect=async()=>{
  if(closed)return
  const controller=new AbortController()
  active=controller
  let lastActivity=Date.now()
  // Rust sends an SSE keepalive every 15 seconds. Reconnect when a proxy or
  // suspended network silently stops forwarding bytes without closing fetch.
  const watchdog=setInterval(()=>{
   if(closed||active!==controller||Date.now()-lastActivity<=60_000)return
   // Some proxies never settle a pending fetch/read after abort. Release the
   // generation first so the new connection can start independently.
   active=null
   controller.abort()
   scheduleRetry()
  },15_000)
  // Aborting a stalled fetch must release its watchdog even if an unusual
  // transport never settles the rejected network operation.
  controller.signal.addEventListener('abort',()=>clearInterval(watchdog),{once:true})
  try{
   const response=await apiFetch('/api/events?after='+(needsSnapshot?'latest':lastSeq),{
    signal:controller.signal,headers:{Accept:'text/event-stream'}
   })
   // Abort can race with a previously resolved fetch. Stale connections must
   // never deliver a second stream of events or change the current cursor.
   if(closed||controller.signal.aborted||active!==controller)return
   if(!response.ok)throw Error('Event stream HTTP '+response.status)
   lastActivity=Date.now()
   if(!response.body||!response.headers.get('Content-Type')?.startsWith('text/event-stream'))
    throw Error('Invalid event stream response')
   const recovering=connected||failed
   connected=true
   failed=false
   down=false
   backoffMs=1000
   callbacks.onConnected?.(recovering)
   const reader=response.body.getReader()
   const decoder=new TextDecoder()
   const frames=new SseFrameDecoder()
   try{
    while(!closed&&!controller.signal.aborted){
     const {done,value}=await reader.read()
     if(done)break
     lastActivity=Date.now()
     for(const frame of frames.feed(decoder.decode(value,{stream:true}))){
      if(closed||controller.signal.aborted)break
      let payload:unknown
      try{payload=JSON.parse(frame.data)}catch{continue}
      if(!payload||typeof payload!=='object'||Array.isArray(payload))continue
      const item=payload as DominionEvent
      if(item.type==='event_stream_cursor'){
       if(typeof item.seq==='number'&&Number.isSafeInteger(item.seq)&&item.seq>=0){
        lastSeq=item.seq
        needsSnapshot=false
       }
       continue
      }
      if(item.type==='event_stream_reset'){
       lastSeq=0
       needsSnapshot=false
       callbacks.onGap?.()
       continue
      }
      const seq=sseSequence(frame,item)
      if(seq!==null){
       needsSnapshot=false
       if(seq<=lastSeq)continue
       if(seq>lastSeq+1)callbacks.onGap?.()
       lastSeq=seq
      }
      try{onEvent(item)}catch{/* one UI listener must not kill the stream */}
     }
    }
   }finally{
    try{await reader.cancel()}catch{}
    reader.releaseLock()
   }
  }catch{
   if(!closed&&!controller.signal.aborted)failed=true
  }finally{
   clearInterval(watchdog)
   // An auth change can replace this attempt before its abort settles.
   // Only the latest connection may schedule a retry.
   if(active===controller){
    active=null
    scheduleRetry()
   }
  }
 }
 const onAuthChanged=()=>{
  if(closed)return
  if(retry!==null){window.clearTimeout(retry);retry=null}
  // New credentials may represent a different owner or a restored engine.
  // Never carry the old stream's dedupe cursor across an auth boundary.
  lastSeq=0
  needsSnapshot=true
  callbacks.onGap?.()
  active?.abort()
  void connect()
 }
 window.addEventListener('dominion-auth-changed',onAuthChanged)
 void connect()
 return ()=>{
  closed=true
  window.removeEventListener('dominion-auth-changed',onAuthChanged)
  if(retry!==null){window.clearTimeout(retry);retry=null}
  active?.abort()
  active=null
 }
}
