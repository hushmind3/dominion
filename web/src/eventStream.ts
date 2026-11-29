import {apiFetch} from './api'
import {SseFrameDecoder,sseSequence} from './sseFrames'

export type DominionEvent={type?:string;kind?:string;seq?:number;[key:string]:any}

/** Authenticated durable event stream with cursor replay and reconnect.
 * Unlike EventSource, fetch sends the existing X-Dominion-Token header.
 * Tokens never appear in URLs or persisted browser storage. */
export function subscribeDominionEvents(onEvent:(event:DominionEvent)=>void):()=>void{
 let closed=false
 let lastSeq=0
 let backoffMs=1000
 let active:AbortController|null=null
 let retry:ReturnType<typeof setTimeout>|null=null
 const connect=async()=>{
  if(closed)return
  const controller=new AbortController()
  active=controller
  try{
   const response=await apiFetch('/api/events?after='+lastSeq,{
    signal:controller.signal,headers:{Accept:'text/event-stream'}
   })
   if(!response.ok)throw Error('Event stream HTTP '+response.status)
   if(!response.body||!response.headers.get('Content-Type')?.startsWith('text/event-stream'))
    throw Error('No event stream body')
   backoffMs=1000
   const reader=response.body.getReader()
   const decoder=new TextDecoder()
   const frames=new SseFrameDecoder()
   try{
    while(!closed&&!controller.signal.aborted){
     const {done,value}=await reader.read()
     if(done)break
     const text=decoder.decode(value,{stream:true})
     for(const frame of frames.feed(text)){
      if(closed||controller.signal.aborted)break
      let item:DominionEvent
      try{
       item=JSON.parse(frame.data)
       if(!item||typeof item!=='object'||Array.isArray(item))continue
      }catch{continue}
      if(item.type==='stream_resync'){
       if(item.reason==='reset')lastSeq=0
       try{onEvent(item)}catch{/* keep the transport healthy */}
       continue
      }
      const seq=sseSequence(frame,item)
      if(seq!==null){
       if(seq<=lastSeq)continue
       lastSeq=seq
      }
      try{onEvent(item)}catch{/* subscriber failures must not close the stream */}
     }
    }
   }finally{
    await reader.cancel().catch(()=>{})
   }
  }catch{/* retry on disconnect or engine restart */}
  finally{
   if(active===controller)active=null
   if(!closed){
    const delay=backoffMs
    backoffMs=Math.min(backoffMs*2,30_000)
    retry=window.setTimeout(()=>{retry=null;void connect()},delay)
   }
  }
 }
 void connect()
 return()=>{
  closed=true
  if(retry!==null){window.clearTimeout(retry);retry=null}
  active?.abort()
  active=null
 }
}
