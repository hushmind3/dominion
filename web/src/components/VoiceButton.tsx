import {useCallback,useEffect,useRef,useState} from 'react'
import {LoaderCircle,Mic} from 'lucide-react'
import {Button} from './Primitives'
import {useLocale} from '../i18n'
import {apiFetch} from '../api'
import {encodePcm16Wav,SilenceEndpoint} from './voiceCapture'
import {stopExclusivePlayback} from './voicePlayback'
import {useVoiceEngineStatus} from './voiceStatus'

type VoiceButtonProps={onText:(text:string)=>void;disabled?:boolean}
type Recording={
 context:AudioContext;stream:MediaStream;source:MediaStreamAudioSourceNode;
 node:ScriptProcessorNode;silent:GainNode;chunks:Float32Array[];timer:number
}
type Phase='idle'|'starting'|'recording'|'transcribing'|'browser'
const MAX_RECORD_MS=90_000

function releaseRecording(recording:Recording){
 window.clearTimeout(recording.timer)
 recording.node.onaudioprocess=null
 recording.source.disconnect()
 recording.node.disconnect()
 recording.silent.disconnect()
 recording.stream.getTracks().forEach(track=>track.stop())
 void recording.context.close().catch(()=>{})
}

/** Browser recognition is used only when available; the local Whisper route
 * requires a real microphone and a running model. Every acquisition and upload
 * is scoped to the component lifetime, including pending permission prompts. */
export function VoiceButton({onText,disabled}:VoiceButtonProps){
 const locale=useLocale()
 const en=locale==='en'
 const [listening,setListening]=useState(false)
 const [busy,setBusy]=useState(false)
 const [error,setError]=useState('')
 const [interim,setInterim]=useState('')
 const status=useVoiceEngineStatus()
 const serverReady=Boolean(status?.whisper?.available)
 const voiceLanguages=status?.whisper?.languages||null
 const mounted=useRef(false)
 const generation=useRef(0)
 const phase=useRef<Phase>('idle')
 const recordingRef=useRef<Recording|null>(null)
 const recognitionRef=useRef<any>(null)
 const uploadRef=useRef<AbortController|null>(null)
 const hasMicrophone=typeof navigator!=='undefined'&&Boolean(navigator.mediaDevices?.getUserMedia)
 const hasBrowserRecognition=typeof window!=='undefined'&&Boolean((window as any).SpeechRecognition||(window as any).webkitSpeechRecognition)
 const serverMatchesLocale=serverReady&&(voiceLanguages===null||voiceLanguages.includes(en?'en':'ko'))
 const available=(serverMatchesLocale&&hasMicrophone)||hasBrowserRecognition
 const unavailableLabel=en?'Voice input needs local Whisper or browser speech recognition.':'음성 입력에는 로컬 Whisper 또는 브라우저 음성인식이 필요합니다.'

 useEffect(()=>{
  mounted.current=true
  return ()=>{
   mounted.current=false
   generation.current++
   uploadRef.current?.abort()
   uploadRef.current=null
   if(recordingRef.current){releaseRecording(recordingRef.current);recordingRef.current=null}
   const recognition=recognitionRef.current
   recognitionRef.current=null
   try{recognition?.abort()}catch{/* already ended */}
   phase.current='idle'
  }
 },[])

 const stopRecording=useCallback(async()=>{
  const recording=recordingRef.current
  if(!recording||phase.current!=='recording')return
  recordingRef.current=null
  phase.current='transcribing'
  setListening(false)
  const ticket=++generation.current
  const chunks=recording.chunks
  const rate=recording.context.sampleRate
  releaseRecording(recording)
  const length=chunks.reduce((sum,chunk)=>sum+chunk.length,0)
  if(length<Math.floor(rate/10)){
   phase.current='idle'
   setError(en?'Recording was too short.':'녹음 시간이 너무 짧습니다.')
   return
  }
  const samples=new Float32Array(length)
  let offset=0
  for(const chunk of chunks){samples.set(chunk,offset);offset+=chunk.length}
  const controller=new AbortController()
  uploadRef.current=controller
  setBusy(true)
  try{
   const response=await apiFetch('/api/voice/transcribe?lang='+(en?'en':'ko'),{
    method:'POST',headers:{'Content-Type':'audio/wav'},body:encodePcm16Wav(samples,rate),signal:controller.signal
   })
   const payload=await response.json().catch(()=>({}))
   if(!response.ok)throw Error(String(payload?.error||response.status))
   if(!mounted.current||ticket!==generation.current||controller.signal.aborted)return
   const text=String(payload?.text||'').trim()
   if(text)onText(text)
   else setError(en?'No speech was recognized.':'인식된 말이 없습니다.')
  }catch(reason){
   if(mounted.current&&ticket===generation.current&&!controller.signal.aborted)
    setError(reason instanceof Error?reason.message:String(reason))
  }finally{
   if(uploadRef.current===controller)uploadRef.current=null
   if(mounted.current&&ticket===generation.current){phase.current='idle';setBusy(false)}
  }
 },[en,onText])

 const startRecording=useCallback(async()=>{
  if(phase.current!=='idle'||!hasMicrophone)return
  phase.current='starting'
  setBusy(true)
  const ticket=++generation.current
  let stream:MediaStream|null=null
  let context:AudioContext|null=null
  try{
   stream=await navigator.mediaDevices.getUserMedia({audio:true})
   if(!mounted.current||ticket!==generation.current){stream.getTracks().forEach(track=>track.stop());return}
   context=new AudioContext()
   const source=context.createMediaStreamSource(stream)
   const node=context.createScriptProcessor(4096,1,1)
   const silent=context.createGain()
   silent.gain.value=0
   const chunks:Float32Array[]=[]
   const endpoint=new SilenceEndpoint()
   node.onaudioprocess=event=>{if(phase.current!=='recording')return;const chunk=new Float32Array(event.inputBuffer.getChannelData(0));chunks.push(chunk);if(endpoint.feed(chunk,context!.sampleRate))void stopRecording()}
   source.connect(node)
   node.connect(silent)
   silent.connect(context.destination)
   const recording:Recording={context,stream,source,node,silent,chunks,timer:0}
   recording.timer=window.setTimeout(()=>{void stopRecording()},MAX_RECORD_MS)
   recordingRef.current=recording
   phase.current='recording'
   setListening(true)
   stream=null;context=null // recorder now owns both resources
  }catch(reason){
   if(mounted.current&&ticket===generation.current)
    setError(reason instanceof Error?reason.message:String(reason))
  }finally{
   stream?.getTracks().forEach(track=>track.stop())
   if(context)void context.close().catch(()=>{})
   if(mounted.current&&ticket===generation.current){
    if(phase.current==='starting')phase.current='idle'
    setBusy(false)
   }
  }
 },[hasMicrophone,stopRecording])

 const startBrowserRecognition=useCallback(()=>{
  if(phase.current!=='idle')return
  const Recognition=(window as any).SpeechRecognition||(window as any).webkitSpeechRecognition
  if(!Recognition){setError(unavailableLabel);return}
  const recognition=new Recognition()
  recognition.lang=en?'en-US':'ko-KR'
  recognition.interimResults=true
  recognition.continuous=false
  recognition.onresult=(event:any)=>{
   if(!mounted.current||recognitionRef.current!==recognition)return
   let finalText='';let interimText=''
   for(let i=event.resultIndex;i<event.results.length;i++){
    const piece=event.results[i][0]?.transcript||''
    if(event.results[i].isFinal)finalText+=piece;else interimText+=piece
   }
   setInterim(interimText.trim())
   if(finalText.trim()){setInterim('');onText(finalText.trim())}
  }
  recognition.onerror=(event:any)=>{
   if(mounted.current&&recognitionRef.current===recognition)setError(String(event?.error||'voice error'))
  }
  recognition.onend=()=>{
   if(recognitionRef.current!==recognition)return
   recognitionRef.current=null
   phase.current='idle'
   if(mounted.current){setListening(false);setInterim('')}
  }
  recognitionRef.current=recognition
  phase.current='browser'
  try{recognition.start();setListening(true)}
  catch(reason){
   recognitionRef.current=null
   phase.current='idle'
   setError(reason instanceof Error?reason.message:String(reason))
  }
 },[en,onText,unavailableLabel])

 useEffect(()=>{
  if(!disabled)return
  if(phase.current==='idle')return
  generation.current++
  uploadRef.current?.abort()
  uploadRef.current=null
  if(recordingRef.current){releaseRecording(recordingRef.current);recordingRef.current=null}
  const recognition=recognitionRef.current
  recognitionRef.current=null
  try{recognition?.abort()}catch{/* already ended */}
  phase.current='idle'
  setBusy(false);setListening(false)
 },[disabled])

 const toggle=useCallback(()=>{
  if(phase.current==='recording'){void stopRecording();return}
  if(phase.current==='browser'){
   try{recognitionRef.current?.stop()}catch{/* already ended */}
   return
  }
  if(phase.current!=='idle')return
  setError('')
  stopExclusivePlayback()
  if(serverMatchesLocale&&hasMicrophone)void startRecording()
  else startBrowserRecognition()
 },[hasMicrophone,serverMatchesLocale,startBrowserRecognition,startRecording,stopRecording])

 const label=listening?(en?'Stop listening':'듣기 중지'):(en?'Voice input':'음성 입력')
 if(!hasMicrophone&&!hasBrowserRecognition)return null
 return <span className="relative inline-flex shrink-0">
  <Button type="button" variant="ghost" size="icon"
   className={'!h-9 !w-9 !border-0 !bg-transparent '+(error?'!text-status-danger':listening?'!text-brand':'!text-ink-muted')}
   title={error||(!available?unavailableLabel:label)} aria-label={label} aria-pressed={listening}
   disabled={disabled||busy||!available} onClick={toggle}>
   {busy?<LoaderCircle size={16} className="animate-spin"/>:<Mic size={16}/>}
  </Button>
  {interim&&!error&&<span aria-live="polite" className="absolute bottom-full right-0 z-50 mb-2 w-60 rounded-lg border border-ink/10 bg-white p-2 text-ui-tiny text-ink-muted shadow-lg">{interim}</span>}
  {error&&<span role="alert" className="absolute bottom-full right-0 z-50 mb-2 w-60 rounded-lg border border-status-danger/30 bg-white p-2 text-ui-tiny text-status-danger shadow-lg">{error}</span>}
 </span>
}
