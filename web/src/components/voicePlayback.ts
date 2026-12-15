/** One answer at a time across every message card, including pending
 * synthesis requests. Ownership is released only by the matching instance. */
let current: {token:symbol;stop:()=>void}|null=null

export function stopExclusivePlayback():void{
 const previous=current
 current=null
 previous?.stop()
}

export function claimExclusivePlayback(stop:()=>void):()=>void{
 const previous=current
 current=null
 previous?.stop()
 const token=Symbol('voice-playback')
 current={token,stop}
 return()=>{
  if(current?.token===token)current=null
 }
}

/** Synthesis chunks are bounded by Unicode code points (Rust chars count),
 * so emoji and other astral characters are never split in half.
 * Latency budget: the first chunk is short (<=180 chars, sentence boundary
 * preferred) so time-to-first-audio is small; later chunks are larger and
 * prefetched during playback, so synthesis never serialises after speech. */
export function splitSpeechText(text:string,maxChars=600):string[]{
 if(!Number.isSafeInteger(maxChars)||maxChars<32)throw new RangeError('Invalid speech chunk size')
 const characters=Array.from(text.trim())
 const result:string[]=[]
 let offset=0
 while(offset<characters.length){
  const limit=result.length===0?Math.min(maxChars,180):maxChars
  const length=Math.min(limit,characters.length-offset)
  let end=offset+length
  if(end<characters.length){
   const min=offset+Math.floor(length*0.4)
   let boundary=-1
   for(let i=end;i>=min;i--){
    if(/[.!?…。\n]/.test(characters[i-1]||'')){boundary=i;break}
   }
   if(boundary>0)end=boundary
   else for(let i=end;i>=min;i--){
    if(/\s/.test(characters[i-1]||'')){end=i;break}
   }
  }
  const chunk=characters.slice(offset,end).join('').trim()
  if(chunk)result.push(chunk)
  offset=end
 }
 return result
}
