/** Shared browser/SDK SSE transport. CR, LF and split CRLF are line
 * terminators; a blank line (not merely one CRLF) dispatches an event.
 * Bound complete as well as incomplete frames and never emit partial JSON. */
export class SseFrameError extends Error {}

export async function* jsonSseFrames(body:ReadableStream<Uint8Array>,limit=2*1024*1024):AsyncGenerator<unknown>{
 const reader=body.getReader(),decoder=new TextDecoder('utf-8',{fatal:true})
 let line='',data:string[]=[],size=0,skipLf=false,first=true
 try {
  while(true){
   const {done,value}=await reader.read()
   if(done){decoder.decode();return}
   const chunk=decoder.decode(value,{stream:true})
   for(const ch of chunk){
    if(first){first=false;if(ch==='\uFEFF')continue}
    if(skipLf){skipLf=false;if(ch==='\n')continue}
    if(ch==='\r'||ch==='\n'){
     if(ch==='\r')skipLf=true
     if(line===''){
      const payload=data.join('\n')
      data=[];size=0
      if(payload){
       let parsed:unknown
       try{parsed=JSON.parse(payload)}catch{throw new SseFrameError('Invalid JSON in SSE frame')}
       yield parsed
      }
     }else{
      if(line.startsWith('data:'))data.push(line.slice(5).replace(/^ /,''))
      else if(line==='data')data.push('')
      line=''
      if(++size>limit)throw new SseFrameError('SSE frame larger than 2 MiB')
     }
    }else{
     size+=ch.length
     if(size>limit)throw new SseFrameError('SSE frame larger than 2 MiB')
     line+=ch
    }
   }
  }
 }finally{
  // Do not let a proxy/tee with a pending cancellation block the consumer.
  void reader.cancel().catch(()=>undefined)
  reader.releaseLock()
 }
}
