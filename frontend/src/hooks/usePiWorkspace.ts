import {useCallback,useEffect,useMemo,useRef,useState} from "react";
import {api,post,events} from "../api";
import type {PiMessage,Transcript,AgentConfig,Model,PiEvent,Stats,PiResources,PiDialog,PiUiState,PiQueue} from "../api";

export type ActivityLog={id:number;kind:"tool"|"info"|"error";text:string;at:string};
const initialSession=()=>{
  try{const value=localStorage.getItem("dominion.pi.session");
    return value&&/^[A-Za-z0-9_-]{1,64}$/.test(value)?value:"general";
  }catch{return "general";}
};
export function usePiWorkspace(){
  const [id,setId]=useState(initialSession);
  const [names,setNames]=useState<string[]>([id]);
  const [listFilter,setListFilter]=useState("");
  const [messages,setMessages]=useState<PiMessage[]>([]);
  const [stats,setStats]=useState<Stats>({});
  const [configuration,setConfiguration]=useState<AgentConfig|null>(null);
  const [resources,setResources]=useState<PiResources|null>(null);
  const [dialog,setDialog]=useState<PiDialog|null>(null);
  const [piStatuses,setPiStatuses]=useState<Record<string,string>>({});
  const [piWidgets,setPiWidgets]=useState<Record<string,string[]>>({});
  const [models,setModels]=useState<Model[]>([]);
  const [modelChoice,setModelChoice]=useState("");
  const [modelDialog,setModelDialog]=useState(false);
  const [prompt,setPrompt]=useState("");
  const [verifyPath,setVerifyPath]=useState("");
  const [verifyContains,setVerifyContains]=useState("");
  const [queueMode,setQueueMode]=useState<"steer"|"followUp">("steer");
  const [piQueue,setPiQueue]=useState<PiQueue>({steering:[],followUp:[],count:0});
  const [busy,setBusy]=useState(false);
  const [sendingId,setSendingId]=useState<string|null>(null);
  const [streaming,setStreaming]=useState("");
  const [online,setOnline]=useState<"loading"|"online"|"offline">("loading");
  const [error,setError]=useState("");
  const [sidebar,setSidebar]=useState(true);
  const [mobileSidebar,setMobileSidebar]=useState(false);
  const [right,setRight]=useState(()=>window.matchMedia("(min-width: 1071px)").matches);
  useEffect(()=>{
    const breakpoint=window.matchMedia("(min-width: 1071px)");
    const onResize=(event:MediaQueryListEvent)=>setRight(event.matches);
    breakpoint.addEventListener("change",onResize);
    return ()=>breakpoint.removeEventListener("change",onResize);
  },[]);
  const [tab,setTab]=useState<"activity"|"config"|"resources"|"files"|"memory">("activity");
  const [logs,setLogs]=useState<ActivityLog[]>([]);
  const current=useRef(id);
  const bottom=useRef<HTMLDivElement>(null);
  const entry=useRef<HTMLTextAreaElement>(null);
  current.current=id;
  const working=busy||sendingId===id;
  const visible=useMemo(()=>names.filter(name=>name.toLowerCase().includes(listFilter.toLowerCase())),[names,listFilter]);
  const label=configuration?.model?configuration.provider+"/"+configuration.model:"모델 선택";
  const activity=useCallback((kind:ActivityLog["kind"],text:string)=>{
    setLogs(old=>[{id:Date.now()+Math.random(),kind,text,
      at:new Date().toLocaleTimeString("ko-KR",{hour:"2-digit",minute:"2-digit"})},...old].slice(0,70));
  },[]);
  const load=useCallback(async(target:string)=>{
    try{
      const [history,model]=await Promise.all([
        api<Transcript>("/api/sessions/"+encodeURIComponent(target)+"/messages"),
        api<AgentConfig>("/api/sessions/"+encodeURIComponent(target)+"/model")
      ]);
      if(current.current!==target)return;
      setMessages(history.messages);setStats(history.stats);setConfiguration(model);
      setBusy(history.running);setOnline("online");setError("");
    }catch(e){if(current.current===target){setOnline("offline");setError((e as Error).message);}}
  },[]);
  const refreshSessions=useCallback(async()=>{
    const found=await api<{sessions:string[]}>("/api/sessions");
    setNames(old=>[...new Set([...old,...found.sessions])]);
  },[]);
  const refreshResources=useCallback(async(target:string)=>{
    try{
      const result=await api<PiResources>("/api/sessions/"+encodeURIComponent(target)+"/resources");
      if(current.current===target)setResources(result);
    }catch(e){if(current.current===target)setError((e as Error).message);}
  },[]);
  useEffect(()=>{
    const target=id;
    current.current=target;
    try{localStorage.setItem("dominion.pi.session",target);}catch{/* storage disabled */}
    setMessages([]);setStreaming("");setBusy(false);setResources(null);
    setDialog(null);setPiStatuses({});setPiWidgets({});
    setPiQueue({steering:[],followUp:[],count:0});
    setLogs([]);setError("");setOnline("loading");setConfiguration(null);
    void load(target);void refreshSessions().catch(()=>{});
    void refreshResources(target);
    void api<PiQueue>("/api/sessions/"+encodeURIComponent(target)+"/queue").then(value=>{
      if(current.current===target)setPiQueue(value);
    }).catch(()=>{});
    void api<PiUiState>("/api/sessions/"+encodeURIComponent(target)+"/ui").then(state=>{
      if(current.current!==target)return;
      setDialog(state.requests[0]??null);setPiStatuses(state.statuses);setPiWidgets(state.widgets);
    }).catch(()=>{});
    const disconnect=events(target,(event:PiEvent)=>{
      if(current.current!==target)return;
      if(event.type==="message_update"&&event.delta)setStreaming(text=>text+event.delta);
      if(event.type==="queue_update"){
        const steering=event.steering??[],followUp=event.followUp??[];
        setPiQueue({steering,followUp,count:steering.length+followUp.length});
      }
      if(event.type==="ui_request"&&event.requestId&&event.kind&&event.title){
        setDialog({requestId:event.requestId,kind:event.kind as PiDialog["kind"],
          title:event.title,message:event.message,options:event.options,
          placeholder:event.placeholder,prefill:event.prefill});
      }
      if(event.type==="ui_closed"&&event.requestId)
        setDialog(old=>old?.requestId===event.requestId?null:old);
      if(event.type==="ui_status"&&event.key)
        setPiStatuses(old=>{const next={...old};
          if(event.text==null)delete next[event.key!];else next[event.key!]=event.text;
          return next;});
      if(event.type==="ui_widget"&&event.key)
        setPiWidgets(old=>{const next={...old};
          if(!event.lines)delete next[event.key!];else next[event.key!]=event.lines;
          return next;});
      if(event.type==="ui_editor"&&typeof event.text==="string")setPrompt(event.text);
      if(event.type==="ui_notification"&&event.message)activity("info",event.message);
      if(event.type==="tool_execution_start")activity("tool",(event.tool??"tool")+" 시작");
      if(event.type==="tool_execution_end")
        activity(event.isError?"error":"info",(event.tool??"tool")+(event.isError?" 실패":" 완료"));
      if(event.type==="agent_end"||event.type==="agent_settled"){
        setStreaming("");void load(target);
      }
    },()=>{if(current.current===target)setOnline("offline");},()=>{if(current.current===target)setOnline("online");});
    return ()=>disconnect();
  },[id,load,refreshSessions,refreshResources,activity]);
  useEffect(()=>{bottom.current?.scrollIntoView({behavior:"smooth",block:"end"});},[messages,streaming]);
  async function send(value=prompt){
    const text=value.trim();if(!text||working)return;
    const target=id;
    setPrompt("");setSendingId(target);setBusy(true);setStreaming("");setError("");
    setMessages(old=>[...old,{id:Date.now(),role:"user",text}]);
    activity("info","Pi 작업 전송");
    try{
      const checks=verifyPath.trim()?[verifyContains.trim()
        ?{kind:"fileContains",path:verifyPath.trim(),contains:verifyContains}
        :{kind:"fileExists",path:verifyPath.trim()}]:undefined;
      const reply=await post<{status:string;verification?:{passed:boolean}}>("/api/sessions/"+encodeURIComponent(target)+"/messages",
        checks?{text,checks}:{text});
      if(current.current===target){
        await load(target);await refreshSessions();
        activity("info",reply.status==="command_handled"?"Pi 확장 명령 처리됨":"Pi 실행 종료");
        if(reply.verification?.passed)activity("info","실제 파일 결과 검증 통과");
      }
    }catch(e){
      if(current.current===target){
        setError((e as Error).message);activity("error",(e as Error).message);await load(target);
      }
    }finally{
      setSendingId(value=>value===target?null:value);
      if(current.current===target)setBusy(false);
    }
  }
  async function queueInstruction(value=prompt){
    const text=value.trim();if(!text||!working)return;
    const target=id;
    try{
      const reply=await post<PiQueue>("/api/sessions/"+encodeURIComponent(target)+"/queue",
        {text,mode:queueMode});
      if(current.current===target){
        setPiQueue(reply);setPrompt("");
        activity("info",queueMode==="steer"?"Pi 방향 수정 지시 전달":"Pi 후속 작업 예약");
      }
    }catch(error){if(current.current===target)setError((error as Error).message);}
  }
  async function clearQueuedInstructions(){
    const target=id;
    try{
      const cleared=await api<PiQueue>("/api/sessions/"+encodeURIComponent(target)+"/queue",{method:"DELETE"});
      if(current.current===target){setPiQueue(cleared);activity("info","Pi 대기 지시 비움");}
    }catch(error){if(current.current===target)setError((error as Error).message);}
  }
  async function stop(){
    const target=id;
    try{
      await post("/api/sessions/"+encodeURIComponent(target)+"/abort");
      if(current.current===target){activity("info","Pi 실행 중단");await load(target);}
    }catch(e){if(current.current===target)setError((e as Error).message);}
  }
  function newSession(){
    const next="session_"+Date.now().toString(36);
    setNames(old=>[next,...old]);setId(next);setMobileSidebar(false);
    setTimeout(()=>entry.current?.focus(),50);
  }
  async function chooseModel(){
    setModelDialog(true);
    try{
      const found=await api<{models:Model[]}>("/api/models");
      setModels(found.models);
      setModelChoice(configuration?.model?configuration.provider+"/"+configuration.model:"");
    }catch(e){setError((e as Error).message);}
  }
  async function applyModel(){
    const found=models.find(m=>m.provider+"/"+m.id===modelChoice);
    if(!found)return;
    try{
      const result=await post<AgentConfig>("/api/sessions/"+encodeURIComponent(id)+"/model",
        {provider:found.provider,model:found.id});
      if(current.current===id){setConfiguration(result);setModelDialog(false);}
    }catch(e){setError((e as Error).message);}
  }
  return {id,setId,names,listFilter,setListFilter,visible,messages,stats,
    configuration,resources,models,modelChoice,setModelChoice,modelDialog,setModelDialog,
    prompt,setPrompt,verifyPath,setVerifyPath,verifyContains,setVerifyContains,
    queueMode,setQueueMode,piQueue,queueInstruction,clearQueuedInstructions,
    working,streaming,online,error,setError,sidebar,setSidebar,
    mobileSidebar,setMobileSidebar,right,setRight,tab,setTab,logs,label,bottom,entry,
    send,stop,newSession,chooseModel,applyModel,refreshResources,
    dialog,piStatuses,piWidgets,
    answerDialog:async(requestId:string,answer:string|boolean|null)=>{
      const target=id;
      await post("/api/sessions/"+encodeURIComponent(target)+"/ui-answer",{requestId,answer});
      if(current.current===target)setDialog(old=>old?.requestId===requestId?null:old);
    },
    refresh:()=>load(id)};
}
export type WorkspaceView=ReturnType<typeof usePiWorkspace>;
