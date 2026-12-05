import {useEffect,useState,useSyncExternalStore} from 'react'
import {Button,SelectInput,TextInput} from '../../components/Primitives'
import {Panel,FormField} from '../../components/UI'
import {piInvoke,onNative} from '../../pi-desktop'
import {getLiveCallController} from './live-call-controller'
import {bindVoiceNavigation} from './bridge'
import type {LiveBinding,LiveVoiceSettings} from './types'
const msg=(e:unknown)=>e instanceof Error?e.message:String(e)
const phases:Record<string,string>={idle:'대기',preparing:'준비', 'acquiring-mic':'마이크 연결',negotiating:'협상',connecting:'연결 중',connected:'통화 중',reconnecting:'재연결',closing:'종료 중',ended:'종료',failed:'실패'}
export function NativeLiveVoice({sessionId,onOpen}:{sessionId?:string;onOpen:(id:string)=>void}){
 const controller=getLiveCallController()
 const view=useSyncExternalStore(controller.subscribe,controller.getSnapshot,controller.getSnapshot)
 const [show,setShow]=useState(false),[share,setShare]=useState(false),[error,setError]=useState('')
 useEffect(()=>bindVoiceNavigation(sessionId,onOpen),[sessionId,onOpen])
 useEffect(()=>onNative('settingsChanged',()=>void controller.refreshStatus()),[controller])
 const call=view.call,active=view.starting||Boolean(call&&!['idle','ended','failed'].includes(call.phase))
 const act=(fn:()=>Promise<void>)=>{setError('');void fn().catch(e=>setError(msg(e)))}
 return <div className="fixed bottom-4 right-4 z-[70] max-w-[min(360px,90vw)]">
 <div className="flex justify-end"><Button size="sm" variant={active?'primary':'secondary'} onClick={()=>{setShow(!show);void controller.refreshStatus()}}>실시간 음성 {active?'· '+(phases[call?.phase||'preparing']||call?.phase):''}</Button></div>
 {(show||active)&&<Panel className="mt-2 p-3 space-y-2 shadow-xl max-h-[55vh] overflow-auto">
 <div className="flex justify-between items-center"><strong className="text-sm">실시간 음성 비서</strong>{!active&&<Button size="sm" variant="ghost" onClick={()=>setShow(false)}>닫기</Button>}</div>
 <p className="text-xs">{phases[call?.phase||'idle']||call?.phase}{call?.workBinding?' · '+call.workBinding.label:''}</p>
 {!active&&<><label className="flex gap-2 text-xs"><input type="checkbox" checked={share} onChange={e=>setShare(e.target.checked)}/>선택한 대화 맥락 공유</label><Button variant="primary" disabled={!view.status?.enabled||!view.status.bindings.some(b=>b.bindingId===view.status?.selectedBindingId&&b.selectable)} onClick={()=>act(()=>controller.start({...(sessionId?{workTarget:{workSessionId:sessionId}}:{}),shareSelectedSessionContext:share}))}>통화 시작</Button><p className="text-xs text-muted">설정에서 실시간 음성 공급자를 지정하세요.</p></>}
 {active&&<div className="flex gap-2 flex-wrap"><Button size="sm" disabled={!call||view.stopping} onClick={()=>act(()=>controller.toggleMute())}>{call?.muted?'마이크 켜기':'음소거'}</Button>{call?.playbackBlocked&&<Button size="sm" onClick={()=>act(()=>controller.resumePlayback())}>재생 재개</Button>}<Button size="sm" variant="danger" disabled={view.stopping} onClick={()=>act(()=>view.starting?controller.cancelStart():controller.end())}>통화 종료</Button></div>}
 {call?.workOperations?.map(o=><div key={o.operationId} className="border-t border-divider pt-2 text-xs"><p>{o.summary||o.workSessionLabel} · {o.execution}</p>{o.resultSummary&&<p>{o.resultSummary}</p>}{o.workSessionId&&<Button size="sm" onClick={()=>onOpen(o.workSessionId!)}>작업 열기</Button>}{o.execution==='running'&&<Button size="sm" onClick={()=>act(async()=>{await piInvoke('liveVoiceStopWorkOperation',{callId:call.callId,operationId:o.operationId})})}>작업 중지</Button>}{o.execution==='queued'&&<Button size="sm" onClick={()=>act(async()=>{await piInvoke('liveVoiceCancelQueuedOperation',{callId:call.callId,operationId:o.operationId})})}>예약 취소</Button>}</div>)}
 <div className="max-h-36 overflow-auto text-xs space-y-1">{view.transcripts.map(t=><p key={t.id}><strong>{t.role==='user'?'나':t.role==='assistant'?'AI':'시스템'}: </strong>{t.text}</p>)}</div>
 {(error||view.errorCode||call?.error?.code)&&<p role="alert" className="text-xs text-rose-700">{error||view.errorCode||call?.error?.code}</p>}
 </Panel>}
 </div>
}
export function NativeLiveVoiceSettings(){
 const [settings,setSettings]=useState<LiveVoiceSettings>({enabled:false,bindings:[]}),[providers,setProviders]=useState<any[]>([]),[error,setError]=useState(''),[busy,setBusy]=useState(false),[loaded,setLoaded]=useState(false)
 const [adapter,setAdapter]=useState<LiveBinding['adapterId']>('openai-realtime'),[provider,setProvider]=useState(''),[model,setModel]=useState(''),[voice,setVoice]=useState(''),[wire,setWire]=useState<'realtime-ga'|'realtime-compat-v1'>('realtime-ga')
 useEffect(()=>{void Promise.all([piInvoke('settingsGet'),piInvoke('providersList')]).then(([s,p])=>{setSettings(s.liveVoice||{enabled:false,bindings:[]});setProviders(p.providers||[]);setLoaded(true)}).catch(e=>setError(msg(e)))},[])
 const save=async(next:LiveVoiceSettings)=>{setBusy(true);setError('');try{await piInvoke('settingsSet',{liveVoice:next});setSettings(next);await getLiveCallController().refreshStatus()}catch(e){setError(msg(e))}finally{setBusy(false)}}
 const add=()=>{if(!provider||!voice.trim()||(adapter!=='codex-live'&&!model.trim())){setError('공급자, 모델 및 음성을 입력하세요.');return}
 const id=crypto.randomUUID(),common={id,providerId:provider,voice:voice.trim()}
 const b:LiveBinding=adapter==='codex-live'?{...common,adapterId:adapter}:adapter==='gemini-live'?{...common,adapterId:adapter,modelId:model.trim()}:{...common,adapterId:adapter,modelId:model.trim(),wireProfile:wire}
 void save({...settings,bindings:[...settings.bindings,b],selectedBindingId:id})}
 const choices=providers.filter(p=>adapter==='codex-live'?p.vendorKey==='openai-codex'&&p.hasOauth:adapter==='gemini-live'?p.vendorKey==='google'&&p.apiStyle==='google_generative_ai'&&!p.hasOauth:!p.hasOauth&&Boolean(p.baseUrl))
 return <Panel className="p-4 space-y-3"><h3 className="font-bold text-sm">실시간 음성 · 순정 Live Voice</h3><label className="flex gap-2 text-xs"><input type="checkbox" checked={settings.enabled} disabled={!loaded||busy} onChange={e=>void save({...settings,enabled:e.target.checked})}/> 실시간 음성 사용</label>
 {settings.bindings.map(b=><div key={b.id} className="flex flex-wrap items-center gap-2 border-t border-divider py-2 text-xs"><strong>{b.adapterId} · {b.voice}</strong><span>{providers.find(p=>p.id===b.providerId)?.name}</span><Button size="sm" disabled={busy} variant={settings.selectedBindingId===b.id?'primary':'secondary'} onClick={()=>void save({...settings,selectedBindingId:b.id})}>선택</Button><Button size="sm" variant="danger" disabled={busy} onClick={()=>{const bindings=settings.bindings.filter(x=>x.id!==b.id);const {selectedBindingId,...rest}=settings;void save({...rest,bindings,...(selectedBindingId!==b.id?{selectedBindingId}:{})})}}>삭제</Button></div>)}
 <FormField label="음성 어댑터"><SelectInput value={adapter} onChange={e=>{setAdapter(e.target.value as LiveBinding['adapterId']);setProvider('');setModel('')}}>{['openai-realtime','gemini-live','codex-live'].map(x=><option key={x}>{x}</option>)}</SelectInput></FormField>
 <FormField label="공급자"><SelectInput value={provider} onChange={e=>setProvider(e.target.value)}><option value="">선택</option>{choices.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</SelectInput></FormField>
 {adapter!=='codex-live'&&<FormField label="실시간 모델 ID"><TextInput value={model} onChange={e=>setModel(e.target.value)}/></FormField>}
 <FormField label="음성 ID"><TextInput value={voice} onChange={e=>setVoice(e.target.value)}/></FormField>
 {adapter==='openai-realtime'&&<SelectInput value={wire} onChange={e=>setWire(e.target.value as typeof wire)}><option>realtime-ga</option><option>realtime-compat-v1</option></SelectInput>}
 <Button disabled={!loaded||busy||settings.bindings.length>=12} onClick={add}>음성 연결 추가</Button>{error&&<p role="alert" className="text-xs text-rose-700">{error}</p>}</Panel>
}
