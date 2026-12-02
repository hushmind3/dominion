import {Check,Cpu,X} from "lucide-react";
import type {WorkspaceView} from "../hooks/usePiWorkspace";
export function ModelDialog({vm}:{vm:WorkspaceView}){
  if(!vm.modelDialog)return null;
  return <div className="modal-backdrop" onMouseDown={e=>{
    if(e.target===e.currentTarget)vm.setModelDialog(false);
  }}>
    <div className="modal" role="dialog" aria-modal="true" aria-label="Pi 모델 변경">
      <div className="modal-head">
        <Cpu size={20}/><strong>Pi 모델 선택</strong>
        <button className="small-icon" onClick={()=>vm.setModelDialog(false)} aria-label="닫기"><X size={19}/></button>
      </div>
      <p>Pi에 등록되고 인증된 모델만 표시됩니다.</p>
      <select aria-label="모델" value={vm.modelChoice} onChange={e=>vm.setModelChoice(e.target.value)}>
        <option value="">모델 선택</option>
        {vm.models.map(m=><option key={m.provider+"/"+m.id} value={m.provider+"/"+m.id}>
          {m.provider} / {m.name}
        </option>)}
      </select>
      {!vm.models.length&&<p>사용 가능한 모델이 없습니다. Pi의 인증과 모델 설정을 확인해주세요.</p>}
      <footer>
        <button onClick={()=>vm.setModelDialog(false)}>취소</button>
        <button disabled={!vm.modelChoice} onClick={()=>void vm.applyModel()}>적용 <Check size={15}/></button>
      </footer>
    </div>
  </div>;
}
