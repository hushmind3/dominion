import {useEffect,useState} from "react";
import {GitBranch,RefreshCcw,Layers3} from "lucide-react";
import {api,post} from "../api";
import type {SessionTree} from "../api";
import type {WorkspaceView} from "../hooks/usePiWorkspace";

// UI actions call native Pi APIs. No DOMINION custom plan/compact/branch loop.
export function PiNativeControls({vm}:{vm:WorkspaceView}){
  const [thinking,setThinking]=useState(vm.configuration?.thinking??"");
  const [tree,setTree]=useState<SessionTree|null>(null);
  const [selected,setSelected]=useState("");
  const [pending,setPending]=useState(false);
  const [status,setStatus]=useState("");
  useEffect(()=>{
    setThinking(vm.configuration?.thinking??"");
    setTree(null);setSelected("");setStatus("");
  },[vm.id,vm.configuration?.thinking]);

  async function perform(action:"thinking"|"compact"|"reload"|"navigate",body:Record<string,unknown>={}){
    if(vm.working||pending)return;
    setPending(true);setStatus("");
    try{
      await post("/api/sessions/"+encodeURIComponent(vm.id)+"/"+action,body);
      setStatus(action==="compact"?"Pi 문맥 압축 완료":
        action==="reload"?"Pi 확장/Skills 갱신 완료":
        action==="navigate"?"Pi 세션 분기 이동 완료":"Pi 사고 수준 변경 완료");
      await vm.refresh();
      if(action==="reload")await vm.refreshResources(vm.id);
      if(action==="navigate"){
        setTree(await api<SessionTree>("/api/sessions/"+encodeURIComponent(vm.id)+"/tree"));
      }
    }catch(error){
      const message=(error as Error).message;
      setStatus("실행 오류: "+message);vm.setError(message);
    }finally{setPending(false);}
  }
  async function inspectTree(){
    setPending(true);
    try{
      const result=await api<SessionTree>("/api/sessions/"+encodeURIComponent(vm.id)+"/tree");
      setTree(result);setSelected(result.leafId??"");
    }catch(error){vm.setError((error as Error).message);}
    finally{setPending(false);}
  }
  return <div className="pi-native">
    <div className="setting">
      <small>PI THINKING LEVEL</small>
      <select aria-label="Pi 사고 수준" value={thinking} disabled={vm.working||pending}
        onChange={event=>{
          const chosen=event.target.value;
          setThinking(chosen);void perform("thinking",{level:chosen});
        }}>
        {(vm.configuration?.thinkingLevels??[vm.configuration?.thinking??"off"]).map(level=>
          <option key={level} value={level}>{level}</option>)}
      </select>
    </div>
    <div className="setting"><small>OFFICIAL PI CONTEXT</small>
      <button disabled={vm.working||pending} onClick={()=>void perform("compact")}>
        <Layers3 size={14}/>Pi 문맥 압축 실행
      </button>
      <p className="resource-note">Pi의 자체 압축 기능을 사용합니다. 모델 호출 비용이 발생할 수 있습니다.</p>
    </div>
    <div className="setting"><small>EXTENSIONS / MCP / SKILLS</small>
      <button disabled={vm.working||pending} onClick={()=>void perform("reload")}>
        <RefreshCcw size={14}/>Pi 공식 리소스 다시 로드
      </button>
    </div>
    <div className="setting"><small>PI SESSION TREE</small>
      <button disabled={vm.working||pending} onClick={()=>void inspectTree()}>
        <GitBranch size={14}/>Pi 대화 분기 조회
      </button>
      {tree&&<>
        <p className="resource-note">{tree.nodes.length}개 노드 · 현재 위치 {tree.leafId??"없음"}{tree.truncated?" · 일부만 표시":""}</p>
        <select aria-label="Pi 분기 선택" value={selected} onChange={e=>setSelected(e.target.value)}>
          <option value="">분기 노드 선택</option>
          {tree.nodes.filter(node=>node.type==="message").map(node=>
            <option key={node.id} value={node.id}>{"—".repeat(Math.min(node.depth,8))} {node.label??node.id.slice(0,10)} ({node.type})</option>)}
        </select>
        <button disabled={!selected||selected===tree.leafId||vm.working||pending}
          onClick={()=>void perform("navigate",{entryId:selected})}>선택 노드로 이동</button>
      </>}
    </div>
    {status&&<p className="resource-note" role="status">{status}</p>}
  </div>;
}
