import {useCallback,useEffect,useRef,useState} from 'react'
import {LoaderCircle,Square,Volume2} from 'lucide-react'
import {Button} from './Primitives'
import {useLocale} from '../i18n'
import {apiFetch} from '../api'

type SpeakButtonProps={text:string}
type TtsStatus={piper?:{available?:boolean}}
type Phase='idle'|'loading'|'playing'

/** A TTS request is cancellable before audio is ready. Playback may not
 * outlive the message, and stale requests never start playing after Stop. */
export function SpeakButton({text}:SpeakButtonProps){
 const locale=useLocale()
 const en=locale==='en'
 const [busy,setBusy]=useState(false)
 const [playing,setPlaying]=useState(false)
 const [serverReady,setServerReady]=useState(false)
 const [error,setError]=useState('')
 const mounted=useRef(false)
 const epoch=useRef(0)
 const phase=useRef<Phase>('idle')
 const audioRef=useRef<HTMLAudioElement|null>(null)
 const objectUrlRef=useRef('')
 const requestRef=useRef<AbortController|null>(null)
 const utteranceRef=useRef<SpeechSynthesisUtterance|null>(null)
 const browserReady=typeof window!=='undefined'&&'speechSynthesis' in window
 const available=serverReady||browserReady

 const stop=useCallback(()=>{
  ++epoch.current
  requestRef.current?.abort()
  requestRef.current=null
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
  const controller=new AbortController()
  void apiFetch('/api/voice/status',{signal:controller.signal}).then(async response=>{
   if(!response.ok)throw Error(String(response.status))
   return response.json() as Promise<TtsStatus>
  }).then(status=>{
   if(mounted.current&&!controller.signal.aborted)setServerReady(Boolean(status?.piper?.available))
  }).catch(()=>{if(mounted.current&&!controller.signal.aborted)setServerReady(false)})
  return()=>{mounted.current=false;controller.abort();stop()}
 },[stop])

 useEffect(()=>{
  if(phase.current!=='idle')stop()
 },[text,stop])

 const speak=useCallback(async()=>{
  if(phase.current!=='idle'){stop();return}
  const body=text.trim()
  if(!body)return
  if(!available){setError(en?'Speech playback is unavailable.':'음성 재생 기능을 사용할 수 없습니다.');return}
  const ticket=++epoch.current
  phase.current='loading'
  setError('');setBusy(true)
  try{
   if(serverReady){
    const controller=new AbortController()
    requestRef.current=controller
    const response=await apiFetch('/api/voice/speak',{
     method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({text:body}),signal:controller.signal
    })
    if(!response.ok){
     const payload=await response.json().catch(()=>({}))
     throw Error(String(payload?.error||response.status))
    }
    const blob=await response.blob()
    if(!mounted.current||ticket!==epoch.current||controller.signal.aborted)return
    const url=URL.createObjectURL(blob)
    const audio=new Audio(url)
    objectUrlRef.current=url
    audioRef.current=audio
    audio.onended=()=>{if(audioRef.current===audio)stop()}
    audio.onerror=()=>{
     if(audioRef.current===audio){stop();if(mounted.current)setError(en?'Audio playback failed.':'음성을 재생하지 못했습니다.')}
    }
    phase.current='playing'
    setPlaying(true);setBusy(false)
    await audio.play()
    return
   }
   if(!browserReady)throw Error(en?'Speech playback is unavailable.':'음성 재생 기능을 사용할 수 없습니다.')
   const utterance=new SpeechSynthesisUtterance(body)
   utterance.lang=en?'en-US':'ko-KR'
   utterance.onend=()=>{if(utteranceRef.current===utterance)stop()}
   utterance.onerror=event=>{
    if(utteranceRef.current===utterance){
     stop()
     if(mounted.current)setError(String(event.error||'speech error'))
    }
   }
   utteranceRef.current=utterance
   window.speechSynthesis.cancel()
   phase.current='playing'
   setPlaying(true);setBusy(false)
   window.speechSynthesis.speak(utterance)
  }catch(reason){
   if(mounted.current&&ticket===epoch.current){
    stop()
    setError(reason instanceof Error?reason.message:String(reason))
   }
  }finally{
   if(requestRef.current?.signal.aborted||ticket===epoch.current)requestRef.current=null
   if(mounted.current&&ticket===epoch.current&&phase.current==='loading'){
    phase.current='idle';setBusy(false)
   }
  }
 },[available,browserReady,en,serverReady,stop,text])

 const active=busy||playing
 const label=active?(en?'Stop reading':'읽기 중지'):(en?'Read aloud':'읽어주기')
 return <span className="relative inline-flex shrink-0">
  <Button className="inline-flex items-center gap-1.5 rounded-lg px-2 py-1 text-ui-tiny text-muted hover:bg-surface-warm"
   onClick={()=>void speak()} disabled={!available&&!active||!text.trim()&&!active}
   title={error||(!available?(en?'No speech engine is available.':'사용 가능한 음성 엔진이 없습니다.'):label)}
   aria-label={label} aria-pressed={active}>
   {busy?<LoaderCircle size={14} className="animate-spin"/>:playing?<Square size={14} fill="currentColor"/>:<Volume2 size={14}/>}
  </Button>
  {error&&<span role="alert" className="absolute bottom-full right-0 z-50 mb-2 w-60 rounded-lg border border-rose-200 bg-white p-2 text-ui-tiny text-rose-700 shadow-lg">{error}</span>}
 </span>
}
