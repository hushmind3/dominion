import {ArrowUp,ChevronDown,Cpu,FolderOpen,Square,X,Zap} from "lucide-react";
import type {WorkspaceView} from "../hooks/usePiWorkspace";
import {Brand} from "./Brand";
import {MessageBubble} from "./MessageBubble";
import {QuickStarts} from "./QuickStarts";
export function ConversationPane({vm}:{vm:WorkspaceView}){
  return <section className="conversation">
    <div className="heading">
      <div><small>PI / AGENT SESSION</small><h1>{vm.id==="general"?"에이전트 워크스페이스":vm.id}</h1></div>
      <button className="model-button" onClick={()=>void vm.chooseModel()}>
        <Cpu size={15}/><span>{vm.label}</span><ChevronDown size={14}/>
      </button>
    </div>
    <div className="scroll">
      {!vm.messages.length&&!vm.streaming?
        <QuickStarts onSelect={vm.setPrompt} templates={vm.resources?.prompts??[]} showWorkflows={vm.configuration?.actionsEnabled??false}/>:
        <div className="message-list">
          {vm.messages.map((item,i)=><MessageBubble key={item.id+"-"+i} item={item}/>)}
          {vm.streaming&&<article className="chat-row"><div className="avatar pi"><Brand/></div>
            <div className="chat-body"><strong className="speaker">DOMINION / PI <span className="live">LIVE</span></strong>
              <div className="chat-text">{vm.streaming}<i className="cursor"/></div>
            </div>
          </article>}
          {vm.working&&!vm.streaming&&<p className="thinking"><Zap size={14}/> Pi 실행 중…</p>}
        </div>}
      <div ref={vm.bottom}/>
    </div>
    {vm.error&&<div className="error"><span>{vm.error}</span>
      <button onClick={()=>vm.setError("")} aria-label="오류 닫기"><X size={15}/></button>
    </div>}
    <div className="compose-wrap">
      <form className="compose" onSubmit={e=>{e.preventDefault();void vm.send();}}>
        <textarea ref={vm.entry} rows={3} aria-label="Pi 작업 입력"
          value={vm.prompt} onChange={e=>vm.setPrompt(e.target.value)}
          placeholder="Pi에게 작업을 지시하세요…"
          onKeyDown={e=>{
            if(e.key==="Enter"&&!e.shiftKey&&!e.nativeEvent.isComposing){
              e.preventDefault();void vm.send();
            }
          }}/>
        <div className="compose-bottom">
          <span><FolderOpen size={14}/> 로컬 작업 폴더</span>
          {vm.working?
            <button className="stop" type="button" onClick={()=>void vm.stop()}>
              <Square size={12} fill="currentColor"/> 중단</button>:
            <button className="send" type="submit" disabled={!vm.prompt.trim()}>
              전송 <ArrowUp size={16}/></button>}
        </div>
      </form>
      <p>Pi의 응답과 실제 작업 결과는 구분해서 확인하세요.</p>
    </div>
  </section>;
}
