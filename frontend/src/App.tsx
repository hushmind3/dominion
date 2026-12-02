import { useCallback,useEffect,useMemo,useRef,useState } from "react";
import { Activity,ArrowRight,ArrowUp,Bot,Check,ChevronDown,ChevronRight,Clock3,Cpu,FileCode2,FolderOpen,GitBranch,Layers3,Menu,MessageSquare,PanelLeftClose,PanelLeftOpen,Plus,Search,Settings2,ShieldCheck,Square,Terminal,Wrench,X,Zap } from "lucide-react";
import { api,post,events,compact } from "./api";
import type { PiMessage,Transcript,AgentConfig,Model,PiEvent,Stats } from "./api";

function Logo(){return <span className="mark">◈</span>;}
function Bubble({item}:{item:PiMessage}){
  const [open,setOpen]=useState(false);
  if(item.role==="tool")return <div className="tool-receipt">
    <button onClick={()=>setOpen(v=>!v)}><Terminal size={14}/><span>{item.tool??"Pi 도구"}</span><em>{item.error?"실패":"실행 기록"}</em>{open?<ChevronDown size={14}/>:<ChevronRight size={14}/>}</button>
    {open&&<pre>{item.text||"출력 없음"}</pre>}
  </div>;
  return <article className="chat-row"><div className={"avatar "+(item.role==="user"?"human":"pi")}>{item.role==="user"?"나":<Logo/>}</div>
    <div className="chat-body"><strong className={item.role==="user"?"speaker user":"speaker"}>{item.role==="user"?"YOU":"DOMINION / PI"}</strong>
      <div className="chat-text">{item.text||((item.calls?.length??0)>0?"도구 실행 요청":"")}</div>
      {!!item.calls?.length&&<div className="chips">{item.calls.map((call)=><span key={call.id}><Wrench size={12}/>{call.name}</span>)}</div>}
    </div></article>;
}
const suggestions=[
  {icon:FileCode2,name:"코드베이스 분석",desc:"현재 구조와 의존성을 확인",prompt:"현재 프로젝트 소스를 직접 읽고 구조·주요 모듈·문제점을 근거와 함께 분석해주세요."},
  {icon:Wrench,name:"실제 코드 수정",desc:"구현과 검증까지 수행",prompt:"현재 작업 공간의 중요한 결함을 하나 찾아 실제 코드로 수정하고 실행 가능한 검증 결과를 보고해주세요."},
  {icon:ShieldCheck,name:"테스트 및 검증",desc:"실제 산출물로 확인",prompt:"현재 프로젝트에서 실행 가능한 테스트를 찾아 실행하고 통과·실패·실행 불가 항목을 구분해 보고해주세요."},
  {icon:GitBranch,name:"다음 작업 이어가기",desc:"기존 작업 맥락 유지",prompt:"AGENTS.md와 docs/HANDOFF.md 및 실제 소스를 읽고 이전 개발의 미완료 항목 중 최우선 과제를 이어서 진행해주세요."}
];
type EventLog={id:number;kind:"tool"|"info"|"error";text:string;at:string};
const stored=()=>{try{return localStorage.getItem("dominion.pi.session")||"general";}catch{return "general";}};
export default function App(){
  const [id,setId]=useState(stored);
  const [names,setNames]=useState<string[]>([id]);
  const [listFilter,setListFilter]=useState("");
  const [messages,setMessages]=useState<PiMessage[]>([]);
  const [stats,setStats]=useState<Stats>({});
  const [configuration,setConfiguration]=useState<AgentConfig|null>(null);
  const [models,setModels]=useState<Model[]>([]);
  const [modelChoice,setModelChoice]=useState("");
  const [modelDialog,setModelDialog]=useState(false);
  const [prompt,setPrompt]=useState("");
  const [busy,setBusy]=useState(false);
  const [sending,setSending]=useState(false);
  const [streaming,setStreaming]=useState("");
  const [online,setOnline]=useState<"loading"|"online"|"offline">("loading");
  const [error,setError]=useState("");
  const [sidebar,setSidebar]=useState(true);
  const [mobileSidebar,setMobileSidebar]=useState(false);
  const [right,setRight]=useState(true);
  const [tab,setTab]=useState<"activity"|"config">("activity");
  const [logs,setLogs]=useState<EventLog[]>([]);
  const current=useRef(id),bottom=useRef<HTMLDivElement>(null),entry=useRef<HTMLTextAreaElement>(null);
  current.current=id;
  const working=busy||sending;
  const activity=useCallback((kind:EventLog["kind"],text:string)=>setLogs(old=>
    [{id:Date.now()+Math.random(),kind,text,at:new Date().toLocaleTimeString("ko-KR",{hour:"2-digit",minute:"2-digit"})},...old].slice(0,50)),[]);
  const load=useCallback(async(target:string)=>{
    try{
      const [history,model]=await Promise.all([
        api<Transcript>("/api/sessions/"+target+"/messages"),
        api<AgentConfig>("/api/sessions/"+target+"/model")
      ]);
      if(current.current!==target)return;
      setMessages(history.messages);setStats(history.stats);setConfiguration(model);
      setBusy(history.running);setOnline("online");setError("");
    }catch(e){if(current.current===target){setOnline("offline");setError((e as Error).message);}}
  },[]);
  const list=useCallback(async()=>{const found=await api<{sessions:string[]}>("/api/sessions");setNames(old=>[...new Set([...old,...found.sessions])]);},[]);
  useEffect(()=>{
    const target=id;current.current=target;
    try{localStorage.setItem("dominion.pi.session",target);}catch{/* private mode */}
    setMessages([]);setStreaming("");setLogs([]);setError("");setOnline("loading");setConfiguration(null);
    void load(target);void list().catch(()=>{});
    const detach=events(target,(event:PiEvent)=>{
      if(current.current!==target)return;
      if(event.type==="message_update"&&event.delta)setStreaming(old=>old+event.delta);
      if(event.type==="tool_execution_start")activity("tool",(event.tool??"tool")+" 시작");
      if(event.type==="tool_execution_end")activity(event.isError?"error":"info",(event.tool??"tool")+(event.isError?" 실패":" 완료"));
      if(event.type==="agent_settled"){setStreaming("");void load(target);}
    },()=>{if(current.current===target)setOnline("offline");});
    return ()=>detach();
  },[id,load,list,activity]);
  useEffect(()=>{bottom.current?.scrollIntoView({behavior:"smooth",block:"end"});},[messages,streaming]);
  const visible=useMemo(()=>names.filter(name=>name.toLowerCase().includes(listFilter.toLowerCase())),[names,listFilter]);
  async function send(value=prompt){
    const text=value.trim();if(!text||working)return;
    const target=id;setPrompt("");setSending(true);setBusy(true);setStreaming("");setError("");
    setMessages(old=>[...old,{id:Date.now(),role:"user",text}]);activity("info","Pi 작업 전송");
    try{
      await post("/api/sessions/"+target+"/messages",{text});
      if(current.current===target){await load(target);await list();activity("info","Pi 실행 종료");}
    }catch(e){if(current.current===target){setError((e as Error).message);activity("error",(e as Error).message);await load(target);}}
    finally{setSending(false);if(current.current===target)setBusy(false);}
  }
  async function stop(){try{await post("/api/sessions/"+id+"/abort");activity("info","Pi 실행 중단");await load(id);}
    catch(e){setError((e as Error).message);}}
  function newSession(){
    const next="session_"+Date.now().toString(36);
    setNames(old=>[next,...old]);setId(next);setMobileSidebar(false);
    setTimeout(()=>entry.current?.focus(),100);
  }
  async function chooseModel(){
    setModelDialog(true);
    try{const result=await api<{models:Model[]}>("/api/models");setModels(result.models);
      setModelChoice(configuration?.model?configuration.provider+"/"+configuration.model:"");}
    catch(e){setError((e as Error).message);}
  }
  async function applyModel(){
    const found=models.find(m=>m.provider+"/"+m.id===modelChoice);if(!found)return;
    try{setConfiguration(await post<AgentConfig>("/api/sessions/"+id+"/model",{provider:found.provider,model:found.id}));setModelDialog(false);}
    catch(e){setError((e as Error).message);}
  }
  const label=configuration?.model?(configuration.provider+"/"+configuration.model):"모델 선택";
  return <div className="app">
    {mobileSidebar&&<button className="scrim" aria-label="메뉴 닫기" onClick={()=>setMobileSidebar(false)}/>}
    <aside className={"sidebar "+(!sidebar?"collapsed ":"")+(mobileSidebar?"mobile-open":"")}>
      <div className="brand"><Logo/><div><strong>DOMINION</strong><small>AGENT WORKSPACE</small></div><button className="small-icon" onClick={()=>setSidebar(false)} aria-label="사이드바 닫기"><PanelLeftClose size={18}/></button></div>
      <button className="new" onClick={newSession}><Plus size={17}/>새 작업 시작 <span>＋</span></button>
      <div className="section-label"><FolderOpen size={14}/>WORKSPACE</div>
      <div className="workspace"><span>D</span><div><strong>DOMINION</strong><small>Official Pi · Local</small></div><ChevronDown size={14}/></div>
      <div className="section-label divider">최근 대화 <em>{names.length}</em></div>
      <label className="search"><Search size={15}/><input placeholder="대화 검색" value={listFilter} onChange={e=>setListFilter(e.target.value)}/></label>
      <div className="session-list">{visible.map(name=><button className={"session "+(name===id?"active":"")} key={name} onClick={()=>{setId(name);setMobileSidebar(false);}}><MessageSquare size={15}/><span>{name==="general"?"기본 작업 공간":name}</span>{name===id&&<span className="active-dot"/>}</button>)}</div>
      <div className="profile"><span>P</span><div><strong>Pi Coding Agent</strong><small>순정 SDK 1.7.0</small></div><span className="green-dot"/></div>
    </aside>
    <main className="main">
      <header className="top"><div className="crumbs">
        {!sidebar&&<button className="small-icon desktop-open" aria-label="사이드바 열기" onClick={()=>setSidebar(true)}><PanelLeftOpen size={19}/></button>}
        <button className="small-icon mobile-menu" onClick={()=>setMobileSidebar(true)} aria-label="메뉴"><Menu size={20}/></button>
        <span>WORKSPACE</span><ChevronRight size={13}/><strong>{id==="general"?"기본 작업 공간":id}</strong>
      </div><div className="top-actions"><span className={"connection "+online}><span/>{online==="online"?"연결됨":online==="loading"?"연결 중":"연결 끊김"}</span><button className="small-icon" title="상태 패널" onClick={()=>setRight(v=>!v)}><Settings2 size={19}/></button></div></header>
      <div className="content">
        <section className="conversation">
          <div className="heading"><div><small>PI / AGENT SESSION</small><h1>{id==="general"?"에이전트 워크스페이스":id}</h1></div>
            <button className="model-button" onClick={()=>void chooseModel()}><Cpu size={15}/><span>{label}</span><ChevronDown size={14}/></button>
          </div>
          <div className="scroll">
            {!messages.length&&!streaming?<div className="welcome">
              <div className="welcome-logo"><Logo/></div><small>YOUR WORKSPACE IS READY</small><h2>무엇을 만들어 볼까요?</h2><p>순정 Pi가 프로젝트를 분석하고 도구를 사용합니다.<br/>실제 실행 결과는 공식 Pi 세션에 저장됩니다.</p>
              <div className="suggestions">{suggestions.map(s=><button key={s.name} onClick={()=>setPrompt(s.prompt)}><s.icon size={20}/><strong>{s.name}</strong><small>{s.desc}</small><ArrowRight size={16}/></button>)}</div>
              <p className="welcome-note"><ShieldCheck size={13}/> Pi 원본의 도구·세션·컨텍스트를 사용합니다.</p>
            </div>:<div className="message-list">
              {messages.map((m,i)=><Bubble key={m.id+"-"+i} item={m}/>)}
              {streaming&&<article className="chat-row"><div className="avatar pi"><Logo/></div><div className="chat-body"><strong className="speaker">DOMINION / PI <span className="live">LIVE</span></strong><div className="chat-text">{streaming}<i className="cursor"/></div></div></article>}
              {working&&!streaming&&<p className="thinking"><Zap size={14}/> Pi 실행 중…</p>}
            </div>}
            <div ref={bottom}/>
          </div>
          {error&&<div className="error"><span>{error}</span><button onClick={()=>setError("")} aria-label="닫기"><X size={15}/></button></div>}
          <div className="compose-wrap"><form className="compose" onSubmit={e=>{e.preventDefault();void send();}}>
            <textarea ref={entry} rows={3} value={prompt} onChange={e=>setPrompt(e.target.value)} placeholder="Pi에게 작업을 지시하세요…" onKeyDown={e=>{if(e.key==="Enter"&&!e.shiftKey&&!e.nativeEvent.isComposing){e.preventDefault();void send();}}}/>
            <div className="compose-bottom"><span><FolderOpen size={14}/> 로컬 작업 폴더</span>{working?
              <button className="stop" type="button" onClick={()=>void stop()}><Square size={12} fill="currentColor"/> 중단</button>:
              <button className="send" type="submit" disabled={!prompt.trim()}>전송 <ArrowUp size={16}/></button>}</div>
            </form><p>Pi의 응답과 실제 작업 결과는 구분해서 확인하세요.</p></div>
        </section>
        {right&&<aside className="inspector"><div className="inspector-header"><span>SESSION DETAILS</span><button className="small-icon" onClick={()=>setRight(false)} aria-label="닫기"><X size={17}/></button></div>
          <nav><button className={tab==="activity"?"on":""} onClick={()=>setTab("activity")}><Activity size={15}/>활동</button><button className={tab==="config"?"on":""} onClick={()=>setTab("config")}><Settings2 size={15}/>설정</button></nav>
          {tab==="activity"?<div className="inspector-content"><div className="state"><div>AGENT STATUS <em>{working?"RUNNING":"IDLE"}</em></div><section><Bot size={23}/><div><strong>{working?"Pi 실행 중":"대기 중"}</strong><small>{working?"도구·모델 실행 기록 중":"다음 작업을 기다립니다"}</small></div></section></div>
            <h3>세션 사용량 <Zap size={15}/></h3><div className="metrics">
              {[["TOTAL TOKENS",compact((stats.tokens?.input??0)+(stats.tokens?.output??0))],["TOOL CALLS",compact(stats.toolCalls)],["CACHE READ",compact(stats.tokens?.cacheRead)],["MESSAGES",compact(stats.totalMessages)]].map(([k,v])=><div key={k}><small>{k}</small><strong>{v}</strong></div>)}
            </div><h3>실시간 활동 <Clock3 size={15}/></h3>
            <div className="activity-feed">{logs.length?logs.map(log=><div key={log.id}><span className={"event-dot "+log.kind}>{log.kind==="tool"?<Terminal size={13}/>:<Check size={13}/>}</span><p>{log.text}<small>{log.at}</small></p></div>):<div className="nothing"><Activity size={25}/><p>아직 실행 기록이 없습니다.</p></div>}</div></div>:
            <div className="inspector-content">
              <h3>공식 Pi 상태</h3>
              <div className="setting"><small>MODEL</small><strong>{label}</strong><button onClick={()=>void chooseModel()}>모델 변경 <ArrowRight size={13}/></button></div>
              <div className="setting"><small>WORKSPACE</small><code>{configuration?.cwd??"확인 중"}</code></div>
              <div className="setting"><small>TOOL PERMISSIONS</small><strong>{configuration?.actionsEnabled?"Pi 기본 도구":"읽기 전용"}</strong></div>
              <div className="setting"><small>ACTIVE PI TOOLS</small><div className="chips">{(configuration?.tools??[]).map(tool=><span key={tool}><Wrench size={12}/>{tool}</span>)}</div></div>
              <div className="setting"><small>SESSION STORAGE</small><strong>Pi JSONL</strong></div>
            </div>}
          <div className="inspector-footer"><ShieldCheck size={16}/>OFFICIAL PI RUNTIME</div>
        </aside>}
      </div>
    </main>
    {modelDialog&&<div className="modal-backdrop" onMouseDown={e=>{if(e.target===e.currentTarget)setModelDialog(false);}}><div className="modal" role="dialog" aria-modal="true" aria-label="Pi 모델 변경"><div className="modal-head"><Cpu size={20}/><strong>Pi 모델 선택</strong><button className="small-icon" onClick={()=>setModelDialog(false)}><X size={19}/></button></div><p>Pi에 등록되고 인증된 모델만 표시됩니다.</p><select value={modelChoice} onChange={e=>setModelChoice(e.target.value)}><option value="">모델 선택</option>{models.map(m=><option key={m.provider+"/"+m.id} value={m.provider+"/"+m.id}>{m.provider} / {m.name}</option>)}</select>{!models.length&&<p>사용 가능한 모델이 없습니다. Pi의 인증과 모델 설정을 확인해주세요.</p>}<footer><button onClick={()=>setModelDialog(false)}>취소</button><button disabled={!modelChoice} onClick={()=>void applyModel()}>적용 <Check size={15}/></button></footer></div></div>}
  </div>;
}
