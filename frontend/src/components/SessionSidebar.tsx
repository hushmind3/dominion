import {ChevronDown,FolderOpen,MessageSquare,PanelLeftClose,Plus,Search} from "lucide-react";
import type {WorkspaceView} from "../hooks/usePiWorkspace";
import {Brand} from "./Brand";
export function SessionSidebar({vm}:{vm:WorkspaceView}){
  return <>
    {vm.mobileSidebar&&<button className="scrim" aria-label="메뉴 닫기" onClick={()=>vm.setMobileSidebar(false)}/>}
    <aside className={"sidebar "+(!vm.sidebar?"collapsed ":"")+(vm.mobileSidebar?"mobile-open":"")}>
      <div className="brand"><Brand/><div><strong>DOMINION</strong><small>AGENT WORKSPACE</small></div>
        <button className="small-icon" onClick={()=>vm.setSidebar(false)} aria-label="사이드바 닫기"><PanelLeftClose size={18}/></button>
      </div>
      <button className="new" onClick={vm.newSession}><Plus size={17}/>새 작업 시작 <span>＋</span></button>
      <div className="section-label"><FolderOpen size={14}/>WORKSPACE</div>
      <div className="workspace"><span>D</span><div><strong>DOMINION</strong><small>Official Pi · Local</small></div><ChevronDown size={14}/></div>
      <div className="section-label divider">최근 대화 <em>{vm.names.length}</em></div>
      <label className="search"><Search size={15}/>
        <input aria-label="대화 검색" placeholder="대화 검색" value={vm.listFilter} onChange={e=>vm.setListFilter(e.target.value)}/>
      </label>
      <div className="session-list">{vm.visible.map(name=>
        <button className={"session "+(name===vm.id?"active":"")} key={name} onClick={()=>{
          vm.setId(name);vm.setMobileSidebar(false);
        }}><MessageSquare size={15}/><span>{name==="general"?"기본 작업 공간":name}</span>
          {name===vm.id&&<span className="active-dot"/>}
        </button>
      )}</div>
      <div className="profile"><span>P</span><div><strong>Pi Coding Agent</strong><small>순정 SDK 1.7.0</small></div><span className="green-dot"/></div>
    </aside>
  </>;
}
