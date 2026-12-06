import {useCallback,useEffect,useRef,useState} from 'react'
import {apiPath,agentPath,getSession,getAgentState,renewLease,piCommand,type PiSnapshot,type PiMessage,type PiEvent,type PiQueue,type PiExtensionRequest,type PiAgentState} from './client'
const emptyQueue=():PiQueue=>({steering:[],followUp:[]})
type ToolRun={id:string;name:string;state:'running'|'completed'|'failed';result?:unknown}
type Connection={id:string;source:EventSource;ready:Promise<void>;close:()=>void;connected:boolean}
const errorText=(e:unknown)=>e instanceof Error?e.message:String(e)
export function usePiSession(onChange:()=>void){
 const [snapshot,setSnapshot]=useState<PiSnapshot>(),[state,setState]=useState<PiAgentState>(),[running,setRunning]=useState<boolean>(),[connected,setConnected]=useState(false)
 const [live,setLive]=useState<PiMessage>(),[tools,setTools]=useState<ToolRun[]>([]),[queue,setQueue]=useState<PiQueue>(emptyQueue)
 const [requests,setRequests]=useState<PiExtensionRequest[]>([]),[notice,setNotice]=useState(''),[error,setError]=useState('')
 const [statuses,setStatuses]=useState<Record<string,string>>({}),[widgets,setWidgets]=useState<Record<string,{lines:string[];placement:string}>>({})
 const connection=useRef<Connection|undefined>(undefined),revision=useRef(0),active=useRef<string|undefined>(undefined),runningRef=useRef<boolean|undefined>(undefined),change=useRef(onChange)
 change.current=onChange
 const report=useCallback((e:unknown)=>setError(errorText(e)),[])
 const refresh=useCallback(async(id:string)=>{
  const n=++revision.current
  const d=await getSession(id)
  if(active.current===id&&revision.current===n)setSnapshot(d)
  return d
 },[])
 const applyState=useCallback((s:PiAgentState)=>{
  setState(s);setQueue(s.queuedMessages||emptyQueue())
  setStatuses(Object.fromEntries((s.extensionStatuses||[]).map(x=>[x.key,x.text])))
  setWidgets(Object.fromEntries((s.extensionWidgets||[]).map(x=>[x.key,{lines:x.lines,placement:x.placement}])))
 },[])
 const markRunning=useCallback((value:boolean|undefined)=>{runningRef.current=value;setRunning(value)},[])
 const disconnect=useCallback(()=>{
  connection.current?.close();connection.current=undefined;active.current=undefined;++revision.current
 },[])
 const connect=useCallback((id:string):Promise<void>=>{
  if(connection.current?.id===id)return connection.current.ready
  disconnect();active.current=id
  setSnapshot(undefined);setState(undefined);setLive(undefined);setTools([]);setRequests([]);setQueue(emptyQueue());setStatuses({});setWidgets({});setNotice('');setError('');markRunning(undefined);setConnected(false)
  let resolve!:()=>void,reject!:(e:Error)=>void,settled=false,closed=false
  const ready=new Promise<void>((ok,fail)=>{resolve=ok;reject=fail});void ready.catch(()=>{})
  const source=new EventSource(apiPath(agentPath(id)+'/events'))
  const own=()=>!closed&&active.current===id
  const fail=(e:Error)=>{if(!settled){settled=true;reject(e)}}
  const timeout=setTimeout(()=>{if(own()&&!settled){report('Pi 이벤트 연결 시간 초과');fail(Error('Pi 이벤트 연결 시간 초과'));close()}},45000)
  const close=()=>{if(closed)return;closed=true;clearTimeout(timeout);clearInterval(lease);source.close();fail(Error('Pi 세션 연결 종료'))}
  const readState=async()=>{const d=await getAgentState(id);if(own()&&d.state){applyState(d.state)}}
  const checkLease=async()=>{const d=await renewLease(id);if(own())markRunning(d.running||d.subagentsActive)}
  const lease=setInterval(()=>{if(own())void checkLease().catch(report)},15000)
  connection.current={id,source,ready,close,connected:false}
  source.onmessage=event=>{
   if(!own())return
   let e:PiEvent;try{e=JSON.parse(event.data)}catch(err){report(err);return}
   switch(e.type){
    case 'connected':
     connection.current!.connected=true;setConnected(true);setNotice('');markRunning(Boolean(e.isStreaming))
     setRequests(old=>old.filter(x=>e.pendingExtensionUiIds?.includes(x.id)))
     setLive(undefined);setTools([]);void refresh(id).catch(report);void readState().catch(report);void checkLease().catch(report)
     if(!settled){settled=true;clearTimeout(timeout);resolve()}break
    case 'startup_error':case 'session_ended':
     report(e.errorMessage||'Pi 세션 종료');markRunning(false);setConnected(false);close();connection.current=undefined;break
    case 'agent_start':markRunning(true);change.current();break
    case 'message_start':
     if(typeof e.message==='object'&&e.message?.role==='assistant')setLive(e.message);break
    case 'message_update':{
     const d=e.assistantMessageEvent
     if(!d||!['text_delta','thinking_delta','text_end','thinking_end'].includes(d.type)||typeof d.contentIndex!=='number')break
     setLive(old=>{
      const content=Array.isArray(old?.content)?[...old.content]:[]
      const index=d.contentIndex!,type=d.type.startsWith('thinking')?'thinking':'text',previous=content[index]
      const key=type==='thinking'?'thinking':'text'
      const value=d.type.endsWith('_end')?(d.content??d.thinking??previous?.[key]??''):(previous?.[key]||'')+(d.delta||'')
      content[index]={type,[key]:value}
      return {...old,role:'assistant',content}
     });break
    }
    case 'message_end':
     void refresh(id).then(()=>{if(own()&&typeof e.message==='object'&&e.message?.role==='assistant')setLive(undefined)}).catch(report);break
    case 'tool_execution_start':
     if(e.toolCallId)setTools(old=>[...old.filter(t=>t.id!==e.toolCallId),{id:e.toolCallId!,name:e.toolName||e.toolCallId!,state:'running'}]);break
    case 'tool_execution_update':
     setTools(old=>old.map(t=>t.id===e.toolCallId?{...t,result:e.partialResult}:t));break
    case 'tool_execution_end':
     setTools(old=>old.map(t=>t.id===e.toolCallId?{...t,state:e.isError?'failed':'completed',result:e.result}:t));break
    case 'queue_update':setQueue({steering:e.steering||[],followUp:e.followUp||[]});break
    case 'prompt_done':case 'agent_settled':case 'prompt_error':
     if(e.type==='prompt_error')report(e.errorMessage||'Pi 요청 실패')
     void refresh(id).then(()=>{if(own())setLive(undefined)}).catch(report)
     void checkLease().catch(report);void readState().catch(report);change.current();break
    case 'extension_error':report(e.error||'Pi 확장 오류');break
    case 'extension_ui_closed':setRequests(old=>old.filter(x=>x.id!==e.id));break
    case 'extension_ui_request':
     if(e.method==='notify')setNotice(typeof e.message==='string'?e.message:'')
     else if(e.method==='setStatus'&&e.statusKey)setStatuses(old=>{const next={...old};if(e.statusText===undefined)delete next[e.statusKey!];else next[e.statusKey!]=e.statusText;return next})
     else if(e.method==='setWidget'&&e.widgetKey)setWidgets(old=>{const next={...old};if(!e.widgetLines)delete next[e.widgetKey!];else next[e.widgetKey!]={lines:e.widgetLines,placement:e.widgetPlacement||'aboveEditor'};return next})
     else if(['confirm','select','input','editor','custom'].includes(e.method))setRequests(old=>[...old.filter(x=>x.id!==e.id),{...e,message:typeof e.message==='string'?e.message:undefined}])
     else if(e.method==='setTitle')change.current()
     else if(e.method==='set_editor_text'||e.method==='editor_paste')setNotice(e.text||'')
     break
   }
  }
  source.onerror=()=>{if(!own())return;connection.current!.connected=false;setConnected(false);if(settled)setNotice('연결이 끊어졌습니다. Pi 세션 재연결 중…')}
  return ready
 },[disconnect,refresh,report,applyState,markRunning])
 const submit=useCallback(async(id:string,body:Record<string,unknown>)=>{
  await connect(id)
  if(active.current!==id||!connection.current?.connected)throw Error('Pi 이벤트 연결을 확인하세요.')
  setError('');await piCommand(id,body)
 },[connect])
 useEffect(()=>()=>disconnect(),[disconnect])
 return {snapshot,state,running,connected,live,tools,queue,requests,notice,error,statuses,widgets,connect,disconnect,refresh,submit,report,setError,markRunning,runningRef}
}
