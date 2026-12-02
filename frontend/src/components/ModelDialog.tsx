import {useEffect,useState} from "react";
import {Check,Cpu,KeyRound,X} from "lucide-react";
import {post} from "../api";
import type {WorkspaceView} from "../hooks/usePiWorkspace";

export function ModelDialog({vm}:{vm:WorkspaceView}){
  const [provider,setProvider]=useState("");
  const [key,setKey]=useState("");
  const [pending,setPending]=useState(false);
  const [notice,setNotice]=useState("");
  useEffect(()=>{if(!vm.modelDialog){setKey("");setNotice("");}},[vm.modelDialog]);
  if(!vm.modelDialog)return null;
  async function connect(){
    if(pending||!provider.trim()||!key.trim())return;
    setPending(true);setNotice("");
    try{
      await post("/api/models/runtime-key",{provider:provider.trim(),key});
      setKey("");
      await vm.chooseModel();
      setNotice("공식 Pi 런타임에 API 키를 적용했습니다. 사용 가능한 모델을 다시 조회했습니다.");
    }catch(error){setNotice("연결 오류: "+(error as Error).message);}
    finally{setPending(false);}
  }
  return <div className="modal-backdrop" onMouseDown={e=>{
    if(e.target===e.currentTarget)vm.setModelDialog(false);
  }}>
    <div className="modal" role="dialog" aria-modal="true" aria-label="Pi 모델 변경">
      <div className="modal-head">
        <Cpu size={20}/><strong>Pi 모델 선택</strong>
        <button className="small-icon" onClick={()=>vm.setModelDialog(false)} aria-label="닫기"><X size={19}/></button>
      </div>
      <p>공식 Pi가 현재 인증·등록한 모델을 표시합니다.</p>
      <select aria-label="모델" value={vm.modelChoice} onChange={e=>vm.setModelChoice(e.target.value)}>
        <option value="">모델 선택</option>
        {vm.models.map(m=><option key={m.provider+"/"+m.id} value={m.provider+"/"+m.id}>
          {m.provider} / {m.name}
        </option>)}
      </select>
      {!vm.models.length&&<p>인증된 모델이 없습니다. 공식 Pi 설정에서 모델을 등록하거나 아래에서 API 키를 연결하세요.</p>}
      <section className="model-auth">
        <h3><KeyRound size={15}/> Pi 모델 API 키 연결</h3>
        <div className="model-auth-inputs">
          <input type="text" aria-label="Pi 제공자 이름" autoComplete="off"
            placeholder="Provider ID (예: openai, anthropic)" value={provider}
            onChange={e=>setProvider(e.target.value)} maxLength={80}/>
          <input type="password" aria-label="API 키" autoComplete="off"
            placeholder="API key (화면에 저장되지 않음)" value={key}
            onChange={e=>setKey(e.target.value)} maxLength={8192}/>
        </div>
        <button type="button" disabled={pending||!provider.trim()||!key.trim()}
          onClick={()=>void connect()}>Pi 런타임에 키 적용</button>
        <p>키는 현재 Node.js 프로세스 메모리에만 적용됩니다. 영구 인증과 OAuth는 공식 Pi CLI의 계정 설정을 사용합니다.</p>
        {notice&&<p role="status" className="model-auth-status">{notice}</p>}
      </section>
      <footer>
        <button onClick={()=>vm.setModelDialog(false)}>취소</button>
        <button disabled={!vm.modelChoice} onClick={()=>void vm.applyModel()}>적용 <Check size={15}/></button>
      </footer>
    </div>
  </div>;
}
