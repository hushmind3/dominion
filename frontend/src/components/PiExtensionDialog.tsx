import {useEffect,useState} from "react";
import {ShieldAlert,X} from "lucide-react";
import type {WorkspaceView} from "../hooks/usePiWorkspace";

export function PiExtensionDialog({vm}:{vm:WorkspaceView}){
  const request=vm.dialog;
  const [answer,setAnswer]=useState("");
  const [pending,setPending]=useState(false);
  useEffect(()=>{setAnswer(request?.prefill??"");setPending(false)},[request?.requestId]);
  if(!request)return null;
  async function submit(choice:string|boolean|null){
    if(!request||pending)return;
    setPending(true);
    try{await vm.answerDialog(request.requestId,choice);}
    catch(error){vm.setError((error as Error).message);setPending(false);}
  }
  return <div className="modal-backdrop pi-dialog-backdrop">
    <div className="modal pi-dialog" role="dialog" aria-modal="true"
      aria-labelledby="pi-dialog-title" aria-describedby="pi-dialog-message">
      <div className="modal-head">
        <ShieldAlert size={21}/>
        <strong id="pi-dialog-title">{request.title}</strong>
        <button className="small-icon" title="닫기" aria-label="요청 거절" disabled={pending}
          onClick={()=>void submit(request.kind==="confirm"?false:null)}><X size={19}/></button>
      </div>
      <p id="pi-dialog-message">{request.message??"Pi 확장이 사용자 입력을 요청했습니다."}</p>
      {request.kind==="select"?
        <div className="pi-dialog-options">{(request.options??[]).map(option=>
          <button key={option} disabled={pending} onClick={()=>void submit(option)}>{option}</button>)}</div>:
      request.kind==="input"||request.kind==="editor"?
        <textarea aria-label="Pi 확장 입력" autoFocus value={answer}
          placeholder={request.placeholder??"답변 입력"} rows={request.kind==="editor"?8:3}
          onChange={e=>setAnswer(e.target.value)}/>:
      <p className="resource-note">이 선택은 실행 중인 공식 Pi 확장에 전달됩니다.</p>}
      <footer>
        <button disabled={pending} onClick={()=>void submit(request.kind==="confirm"?false:null)}>취소{request.kind==="confirm"?" · 거절":""}</button>
        {request.kind==="confirm"?
          <button disabled={pending} onClick={()=>void submit(true)}>허용</button>:
          request.kind==="select"?null:
          <button disabled={pending} onClick={()=>void submit(answer)}>전달</button>}
      </footer>
    </div>
  </div>;
}
