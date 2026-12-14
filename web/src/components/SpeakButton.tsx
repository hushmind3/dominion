import {useCallback,useEffect,useRef,useState} from 'react'
import {LoaderCircle,Square,Volume2} from 'lucide-react'
import {Button} from './Primitives'
import {useLocale} from '../i18n'
import {apiFetch} from '../api'
import {claimExclusivePlayback,splitSpeechText} from './voicePlayback'
import {useVoiceEngineStatus} from './voiceStatus'

type SpeakButtonProps={text:string}
type Phase='idle'|'loading'|'playing'

/** One active voice across all messages. Stop cancels both the pending Piper
 * request and the current audio/utterance without letting stale work restart. */
export function SpeakButton({text}:SpeakButtonProps){
 const locale=useLocale()
 const en=locale==='en'
 const [busy,setBusy]=useState(false)
 const [playing,setPlaying]=useState(false)
 const status=useVoiceEngineStatus()
 const serverReady=Boolean(status?.piper?.available &&
  (!Array.isArray(status?.piper?.languages)||status.piper.languages.includes(en?'en':'ko')))
 const [error,setError]=useState('')
 const mounted=useRef(false)
 const epoch=useRef(0)
 const phase=useRef<Phase>('idle')
 const audioRef=useRef<HTMLAudioElement|null>(null)
 const objectUrlRef=useRef('')
 const requestRef=useRef<Set<AbortController>>(new Set())
 const utteranceRef=useRef<SpeechSynthesisUtterance|null>(null)
 const pendingFinishRef=useRef<(()=>void)|null>(null)
 const releaseOwnerRef=useRef<(()=>void)|null>(null)
 const browserReady=typeof window!=='undefined'&&'speechSynthesis' in window
 const available=serverReady||browserReady

 const stop=useCallback(()=>{
  ++epoch.current
  const release=releaseOwnerRef.current
  releaseOwnerRef.current=null
  release?.()
  requestRef.current.forEach(controller=>controller.abort())
  requestRef.current.clear()
  const finish=pendingFinishRef.current
  pendingFinishRef.current=null
  finish?.()
  const audio=audioRef.current
  audioRef.current=null
  if(audio){audio.onended=null;audio.onerror=null;audio.pause();audio.removeAttribute('src');audio.load()}
  if(objectUrlRef.current){URL.revokeObjectURL(objectUrlRef.current);objectUrlRef.current=''}
  if(utteranceRef.current){
   utteranceRef.current.onend=null
   utteranceRef.current.onerror=null
   utteranceRef.current=null
   if(typeof window!=='undefined'&&'speechSynthesis' in window)window.speechSynthesis.cancel()
  }
  phase.current='idle'
  if(mounted.current){setBusy(false);setPlaying(false)}
 },[])

 useEffect(()=>{
  mounted.current=true
  return()=>{mounted.current=false;stop()}
 },[stop])

 useEffect(()=>{
  if(phase.current!=='idle')stop()
 },[text,stop])

 const playAudio=useCallback(async(blob:Blob)=>{
  const url=URL.createObjectURL(blob)
  const audio=new Audio(url)
  audioRef.current=audio
  objectUrlRef.current=url
  await new Promise<void>((resolve,reject)=>{
   let settled=false
   const finish=(reason?:Error)=>{
    if(settled)return
    settled=true
    if(pendingFinishRef.current===cancel)pendingFinishRef.current=null
    audio.onended=null;audio.onerror=null
    if(audioRef.current===audio)audioRef.current=null
    audio.pause();audio.removeAttribute('src');audio.load()
    if(objectUrlRef.current===url){URL.revokeObjectURL(url);objectUrlRef.current=''}
    if(reason)reject(reason)
    else resolve()
   }
   const cancel=()=>finish()
   pendingFinishRef.current=cancel
   audio.onended=()=>finish()
   audio.onerror=()=>finish(new Error(en?'Audio playback failed.':'음성 재생에 실패했습니다.'))
   void audio.play().catch(reason=>finish(reason instanceof Error?reason:new Error(String(reason))))
  })
 },[en])

 const playBrowser=useCallback(async(chunk:string)=>{
  const utterance=new SpeechSynthesisUtterance(chunk)
  utterance.lang=en?'en-US':'ko-KR'
  utteranceRef.current=utterance
  await new Promise<void>((resolve,reject)=>{
   let settled=false
   const finish=(reason?:Error)=>{
    if(settled)return
    settled=true
    if(pendingFinishRef.current===cancel)pendingFinishRef.current=null
    utterance.onend=null;utterance.onerror=null
    if(utteranceRef.current===utterance)utteranceRef.current=null
    if(reason)reject(reason)
    else resolve()
   }
   const cancel=()=>finish()
   pendingFinishRef.current=cancel
   utterance.onend=()=>finish()
   utterance.onerror=event=>finish(new Error(String(event.error||'speech error')))
   window.speechSynthesis.speak(utterance)
  })
 },[en])

 const speak=useCallback(async()=>{
  if(phase.current!=='idle'){stop();return}
  const chunks=splitSpeechText(text)
  if(!chunks.length)return
  if(!available){setError(en?'Speech playback is unavailable.':'음성 재생 기능을 사용할 수 없습니다.');return}
  const ticket=++epoch.current
  releaseOwnerRef.current=claimExclusivePlayback(stop)
  phase.current='loading'
  setError('');setBusy(true);setPlaying(false)
  const fetchChunk=async(chunk:string):Promise<Blob>=>{
   const controller=new AbortController()
   requestRef.current.add(controller)
   try{
    const response=await apiFetch('/api/voice/speak',{
     method:'POST',headers:{'Content-Type':'application/json'},
     body:JSON.stringify({text:chunk,language:en?'en':'ko'}),signal:controller.signal
    })
    if(!response.ok){
     const payload=await response.json().catch(()=>({}))
     throw Error(String(payload?.error||response.status))
    }
    return await response.blob()
   }finally{requestRef.current.delete(controller)}
  }
  try{
   // Prefetch: synthesis of the next chunk overlaps playback of the
   // current one, so gaps between sentences are not synthesis time.
   let pending:Promise<Blob>|null=serverReady?fetchChunk(chunks[0]):null
   pending?.catch(()=>{/* surfaced when awaited below */})
   for(let index=0;index<chunks.length;index++){
    if(!mounted.current||ticket!==epoch.current)return
    if(serverReady){
     const blob=await pending!
     if(!mounted.current||ticket!==epoch.current)return
     pending=index+1<chunks.length?fetchChunk(chunks[index+1]):null
     pending?.catch(()=>{/* surfaced when awaited below */})
     phase.current='playing'
     setPlaying(true);setBusy(false)
     await playAudio(blob)
    }else{
     if(!browserReady)throw Error(en?'Speech playback is unavailable.':'음성 재생 기능을 사용할 수 없습니다.')
     phase.current='playing'
     setPlaying(true);setBusy(false)
     await playBrowser(chunks[index])
    }
   }
   if(mounted.current&&ticket===epoch.current)stop()
  }catch(reason){
   if(mounted.current&&ticket===epoch.current){
    stop()
    setError(reason instanceof Error?reason.message:String(reason))
   }
  }
 },[available,browserReady,en,playAudio,playBrowser,serverReady,stop,text])

 const active=busy||playing
 const label=active?(en?'Stop reading':'읽기 중지'):(en?'Read aloud':'읽어주기')
 return <span className="relative inline-flex shrink-0">
  <Button className="inline-flex items-center gap-1.5 rounded-lg px-2 py-1 text-ui-tiny text-muted hover:bg-surface-warm"
   onClick={()=>void speak()} disabled={(!available&&!active)||(!text.trim()&&!active)}
   title={error||(!available?(en?'No speech engine is available.':'사용 가능한 음성 엔진이 없습니다.'):label)}
   aria-label={label} aria-pressed={active}>
   {busy?<LoaderCircle size={14} className="animate-spin"/>:playing?<Square size={14} fill="currentColor"/>:<Volume2 size={14}/>}
  </Button>
  {error&&<span role="alert" className="absolute bottom-full right-0 z-50 mb-2 w-60 rounded-lg border border-status-danger/30 bg-white p-2 text-ui-tiny text-status-danger shadow-lg">{error}</span>}
 </span>
}
