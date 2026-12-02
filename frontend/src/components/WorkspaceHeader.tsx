import {ChevronRight,Menu,PanelLeftOpen,Settings2} from "lucide-react";
import type {WorkspaceView} from "../hooks/usePiWorkspace";
export function WorkspaceHeader({vm}:{vm:WorkspaceView}){
  return <header className="top">
    <div className="crumbs">
      {!vm.sidebar&&<button className="small-icon desktop-open" onClick={()=>vm.setSidebar(true)} aria-label="사이드바 열기"><PanelLeftOpen size={19}/></button>}
      <button className="small-icon mobile-menu" onClick={()=>vm.setMobileSidebar(true)} aria-label="메뉴"><Menu size={20}/></button>
      <span>WORKSPACE</span><ChevronRight size={13}/><strong>{vm.id==="general"?"기본 작업 공간":vm.id}</strong>
    </div>
    <div className="top-actions">
      <span className={"connection "+vm.online}><span/>{vm.online==="online"?"연결됨":vm.online==="loading"?"연결 중":"연결 끊김"}</span>
      <button className="small-icon" title="상태 패널" aria-label="상태 패널" onClick={()=>vm.setRight(v=>!v)}><Settings2 size={19}/></button>
    </div>
  </header>;
}
