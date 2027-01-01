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

/** Browser speech synthesis ignores promise completion alone: the utterance
 * queue must be cancelled explicitly, even after its handlers are detached. */
export function cancelSpeechSynthesis(target?: {speechSynthesis?: {cancel?:()=>void}}):void{
 const host=target??(typeof window!=='undefined'&&'speechSynthesis' in window?window:undefined)
 host?.speechSynthesis?.cancel?.()
}

/** Synthesis chunks are bounded by Unicode code points (Rust chars count),
 * so emoji and other astral characters are never split in half. */
export function splitSpeechText(text:string,maxChars=1500):string[]{
 if(!Number.isSafeInteger(maxChars)||maxChars<32)throw new RangeError('Invalid speech chunk size')
 const characters=Array.from(text.trim())
 const result:string[]=[]
 let offset=0
 while(offset<characters.length){
  const length=Math.min(maxChars,characters.length-offset)
  let end=offset+length
  if(end<characters.length){
   const min=offset+Math.floor(length*0.55)
   for(let i=end;i>=min;i--){
    if(/\s/.test(characters[i-1]||'')){end=i;break}
   }
  }
  const chunk=characters.slice(offset,end).join('').trim()
  if(chunk)result.push(chunk)
  offset=end
 }
 return result
}
