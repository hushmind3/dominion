/** Incremental decoding of SSE frames. Supports server LF/CRLF framing,
 * comments and multi-line data without depending on the EventSource API. */
export type SseFrame={data:string;id?:string}
export class SseFrameDecoder{
 private buffer=''
 feed(chunk:string):SseFrame[]{
  this.buffer+=chunk
  const output:SseFrame[]=[]
  let boundary:RegExpExecArray|null
  while((boundary=/\r?\n\r?\n/.exec(this.buffer))!==null){
   const raw=this.buffer.slice(0,boundary.index)
   this.buffer=this.buffer.slice(boundary.index+boundary[0].length)
   const data:string[]=[]
   let id:string|undefined
   for(const line of raw.split(/\r?\n/)){
    if(!line||line.startsWith(':'))continue
    const colon=line.indexOf(':')
    const name=colon>=0?line.slice(0,colon):line
    const rawValue=colon>=0?line.slice(colon+1):''
    const value=rawValue.startsWith(' ')?rawValue.slice(1):rawValue
    if(name==='data')data.push(value)
    else if(name==='id'&&!value.includes('\0'))id=value
   }
   if(data.length)output.push({data:data.join('\n'),...(id!==undefined?{id}:{})})
  }
  if(this.buffer.length>16*1024*1024)throw new RangeError('SSE event exceeds 16 MiB')
  return output
 }
}

export function sseSequence(frame:SseFrame,payload:Record<string,unknown>):number|null{
 const raw=frame.id&&/^\d+$/.test(frame.id)?Number(frame.id):payload.seq
 return typeof raw==='number'&&Number.isSafeInteger(raw)&&raw>0?raw:null
}

/** Durable cursor reducer. A restored database may restart sequence numbering
 * at 1; server-issued resync is the sole event allowed to rewind the cursor. */
export function consumeSseFrame(lastSeq:number,frame:SseFrame,payload:Record<string,unknown>):
 {deliver:boolean;cursor:number}{
 if(payload.type==='stream_synced'){
  const cursor=payload.cursor
  return typeof cursor==='number'&&Number.isSafeInteger(cursor)&&cursor>=0
   ? {deliver:true,cursor}
   : {deliver:false,cursor:lastSeq}
 }
 if(payload.type==='stream_resync'){
  return {deliver:true,cursor:payload.reason==='reset'?0:lastSeq}
 }
 const seq=sseSequence(frame,payload)
 if(seq!==null&&seq<=lastSeq)return {deliver:false,cursor:lastSeq}
 return {deliver:true,cursor:seq??lastSeq}
}

/** The Rust SSE route emits a keepalive every 15 seconds. A long silence
 * indicates a dead connection even if fetch/read promises never reject. */
export function streamStalled(lastActivity:number,now:number,timeoutMs=60_000):boolean{
 return Number.isFinite(lastActivity)&&Number.isFinite(now)&&
  now>=lastActivity&&now-lastActivity>timeoutMs
}
