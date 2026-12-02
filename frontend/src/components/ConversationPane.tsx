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
      <form className="compose" onSubmit={e=>{e.preventDefault();void (vm.working?vm.queueInstruction():vm.send());}}>
        <textarea ref={vm.entry} rows={3} aria-label="Pi 작업 입력"
          value={vm.prompt} onChange={e=>vm.setPrompt(e.target.value)}
          placeholder="Pi에게 작업을 지시하세요…"
          onKeyDown={e=>{
            if(e.key==="Enter"&&!e.shiftKey&&!e.nativeEvent.isComposing){
              e.preventDefault();void (vm.working?vm.queueInstruction():vm.send());
            }
          }}/>
        <details className="verify-options">
          <summary>실제 파일 결과 검증 조건 (선택)</summary>
          <div>
            <input type="text" value={vm.verifyPath} aria-label="검증할 파일 상대 경로"
              onChange={e=>vm.setVerifyPath(e.target.value)} placeholder="예: src/output.txt"/>
            <input type="text" value={vm.verifyContains} aria-label="파일에 포함할 문자열"
              onChange={e=>vm.setVerifyContains(e.target.value)}
              placeholder="포함 문자열 (빈칸이면 파일 존재만 확인)" disabled={!vm.verifyPath.trim()}/>
          </div>
        </details>
        {vm.piQueue.count>0&&<div className="pi-queued-state">
          <span>Pi 예약 지시 {vm.piQueue.count}개</span>
          {vm.piQueue.steering.map((text,i)=><small key={"s"+i}>방향 수정 · {text}</small>)}
          {vm.piQueue.followUp.map((text,i)=><small key={"f"+i}>후속 작업 · {text}</small>)}
          <button type="button" onClick={()=>void vm.clearQueuedInstructions()}>예약 비우기</button>
        </div>}
        <div className="compose-bottom">
          <span><FolderOpen size={14}/> 로컬 작업 폴더</span>
          {vm.working?<div className="pi-queue-actions">
            <select aria-label="Pi 실행 중 지시 방식" value={vm.queueMode}
              onChange={e=>vm.setQueueMode(e.target.value as "steer"|"followUp")}>
              <option value="steer">방향 수정</option>
              <option value="followUp">후속 작업</option>
            </select>
            <button className="send" type="submit" disabled={!vm.prompt.trim()}>
              전달 <ArrowUp size={15}/>
            </button>
            <button className="stop" type="button" onClick={()=>void vm.stop()}>
              <Square size={12} fill="currentColor"/> 중단</button>
          </div>:
            <button className="send" type="submit" disabled={!vm.prompt.trim()}>
              전송 <ArrowUp size={16}/></button>}
        </div>
      </form>
      <p>Pi의 응답과 실제 작업 결과는 구분해서 확인하세요.</p>
    </div>
  </section>;
}
