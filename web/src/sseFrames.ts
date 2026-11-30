/** Streaming SSE framing per the event-stream line rules: LF, CRLF, or CR.
 * An event is dispatched only after a blank line; heartbeat comments are ignored. */
export type SseFrame={data:string;id?:string}
const MAX_FRAME=16*1024*1024
export class SseFrameDecoder {
 private buffer=''
 private data:string[]=[]
 private id:string|undefined
 private frameChars=0
 private pendingLf=false

 feed(chunk:string):SseFrame[]{
  // A CR at the end of a read was already consumed as a terminator. Ignore
  // only its optional LF if it arrives in the next network chunk.
  if(this.pendingLf && chunk.length){
   if(chunk.startsWith('\n'))chunk=chunk.slice(1)
   this.pendingLf=false
  }
  this.buffer+=chunk
  const result:SseFrame[]=[]
  let index=0
  while(index<this.buffer.length){
   const start=index
   while(index<this.buffer.length && this.buffer[index]!=='\n' && this.buffer[index]!=='\r')index++
   if(index===this.buffer.length){
    index=start
    break
   }
   const line=this.buffer.slice(start,index)
   if(this.buffer[index]==='\r'){
    index++
    if(this.buffer[index]==='\n')index++
    else if(index===this.buffer.length)this.pendingLf=true
   }else index++
   if(line===''){
    if(this.data.length)result.push({data:this.data.join('\n'),...(this.id!==undefined?{id:this.id}:{})})
    this.data=[]
    this.id=undefined
    this.frameChars=0
    continue
   }
   this.frameChars+=line.length
   if(this.frameChars>MAX_FRAME)throw new RangeError('SSE event exceeds 16 MiB')
   if(line.startsWith(':'))continue
   const colon=line.indexOf(':')
   const field=colon<0?line:line.slice(0,colon)
   const rawValue=colon<0?'':line.slice(colon+1)
   const value=rawValue.startsWith(' ')?rawValue.slice(1):rawValue
   if(field==='data')this.data.push(value)
   else if(field==='id'&&!value.includes('\0'))this.id=value
  }
  this.buffer=this.buffer.slice(index)
  if(this.frameChars+this.buffer.length>MAX_FRAME)throw new RangeError('SSE event exceeds 16 MiB')
  return result
 }
}

export function sseSequence(frame:SseFrame,payload:Record<string,unknown>):number|null{
 const raw=frame.id&&/^\d+$/.test(frame.id)?Number(frame.id):payload.seq
 return typeof raw==='number'&&Number.isSafeInteger(raw)&&raw>0?raw:null
}
