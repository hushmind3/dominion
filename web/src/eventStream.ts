import {apiFetch} from './api'
import {SseFrameDecoder,consumeSseFrame,streamStalled} from './sseFrames'

export type DominionEvent={type?:string;kind?:string;seq?:number;[key:string]:any}

/** Authenticated durable event stream. Fetch carries X-Dominion-Token while
 * reconnect replay uses only a non-secret in-memory sequence cursor. */
export function subscribeDominionEvents(onEvent:(event:DominionEvent)=>void):()=>void{
 let closed=false
 let lastSeq=0
 let initialSync=true
 let backoffMs=1000
 let lastActivity=Date.now()
 let active:AbortController|null=null
 let retry:number|null=null
 const scheduleRetry=()=>{
  if(closed||retry!==null)return
  const delay=backoffMs
  backoffMs=Math.min(backoffMs*2,30_000)
  retry=window.setTimeout(()=>{retry=null;void connect()},delay)
 }
 const connect=async()=>{
  if(closed||active)return
  const controller=new AbortController()
  active=controller
  lastActivity=Date.now()
  // A hung proxy can hold both fetch() and reader.read() open indefinitely.
  // The server sends a 15-second keepalive, so a 60-second silent connection
  // needs a new connection even when abort never settles the old Promise.
  const watchdog=window.setInterval(()=>{
   if(closed||active!==controller||!streamStalled(lastActivity,Date.now()))return
   active=null
   controller.abort()
   scheduleRetry()
  },15_000)
  controller.signal.addEventListener('abort',()=>window.clearInterval(watchdog),{once:true})
  try{
   const response=await apiFetch('/api/events?after='+(initialSync?'latest':lastSeq),{
    signal:controller.signal,headers:{Accept:'text/event-stream'}
   })
   if(closed||controller.signal.aborted||active!==controller)return
   if(!response.ok)throw Error('Event stream HTTP '+response.status)
   if(!response.body||!response.headers.get('Content-Type')?.startsWith('text/event-stream'))
    throw Error('No event stream body')
   backoffMs=1000
   lastActivity=Date.now()
   const reader=response.body.getReader()
   const decoder=new TextDecoder()
   const frames=new SseFrameDecoder()
   try{
    while(!closed&&!controller.signal.aborted&&active===controller){
     const {done,value}=await reader.read()
     if(closed||controller.signal.aborted||active!==controller)break
     if(done)break
     lastActivity=Date.now()
     for(const frame of frames.feed(decoder.decode(value,{stream:true}))){
      if(closed||controller.signal.aborted||active!==controller)break
      let item:DominionEvent
      try{
       item=JSON.parse(frame.data)
       if(!item||typeof item!=='object'||Array.isArray(item))continue
      }catch{continue}
      const accepted=consumeSseFrame(lastSeq,frame,item)
      lastSeq=accepted.cursor
      if(item.type==='stream_synced'&&accepted.deliver)initialSync=false
      if(!accepted.deliver)continue
      try{onEvent(item)}catch{/* a subscriber must not poison transport */}
     }
    }
   }finally{
    // reader.cancel can also hang on a broken proxy. Cleanup is best effort;
    // the next connection is never held hostage by an old reader's settlement.
    void reader.cancel().catch(()=>{})
   }
  }catch{/* retry if backend/proxy restarts */}
  finally{
   window.clearInterval(watchdog)
   if(active===controller){
    active=null
    scheduleRetry()
   }
  }
 }
 const wake=()=>{
  if(closed)return
  if(active&&!streamStalled(lastActivity,Date.now()))return
  active?.abort()
  active=null
  if(retry!==null){window.clearTimeout(retry);retry=null}
  void connect()
 }
 const onVisible=()=>{if(document.visibilityState==='visible')wake()}
 const onOwnerTokenChanged=()=>{
  if(closed)return
  // The new token may point at a different authorization context. Neither an
  // old live connection nor its historical sequence cursor can be reused.
  const previous=active
  active=null
  previous?.abort()
  lastSeq=0
  initialSync=true
  backoffMs=1000
  if(retry!==null){window.clearTimeout(retry);retry=null}
  void connect()
 }
 window.addEventListener('dominion-owner-token-change',onOwnerTokenChanged)
 window.addEventListener('online',wake)
 window.addEventListener('focus',wake)
 document.addEventListener('visibilitychange',onVisible)
 void connect()
 return()=>{
  closed=true
  if(retry!==null){window.clearTimeout(retry);retry=null}
  active?.abort()
  active=null
  window.removeEventListener('dominion-owner-token-change',onOwnerTokenChanged)
  window.removeEventListener('online',wake)
  window.removeEventListener('focus',wake)
  document.removeEventListener('visibilitychange',onVisible)
 }
}
