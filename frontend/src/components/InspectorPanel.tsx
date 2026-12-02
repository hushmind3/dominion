import {Activity,ArrowRight,BookOpen,Bot,Check,Clock3,Download,Settings2,ShieldCheck,Terminal,Wrench,X,Zap} from "lucide-react";
import {compact} from "../api";
import {WorkspaceFileBrowser} from "./WorkspaceFileBrowser";
import {MemoryPanel} from "./MemoryPanel";
import type {WorkspaceView} from "../hooks/usePiWorkspace";
import {PiNativeControls} from "./PiNativeControls";

export function InspectorPanel({vm}:{vm:WorkspaceView}){
  if(!vm.right)return null;
  return <>
    <button className="inspector-scrim" aria-label="상태 패널 닫기"
      onClick={()=>vm.setRight(false)}/>
    <aside className="inspector">
    <div className="inspector-header"><span>SESSION DETAILS</span>
      <button className="small-icon" aria-label="정보 패널 닫기" onClick={()=>vm.setRight(false)}><X size={17}/></button>
    </div>
    <nav>
      <button className={vm.tab==="activity"?"on":""} onClick={()=>vm.setTab("activity")}><Activity size={15}/>활동</button>
      <button className={vm.tab==="config"?"on":""} onClick={()=>vm.setTab("config")}><Settings2 size={15}/>설정</button>
      <button className={vm.tab==="resources"?"on":""} onClick={()=>{
        vm.setTab("resources");void vm.refreshResources(vm.id);
      }}><Wrench size={15}/>Pi 도구</button>
      <button className={vm.tab==="files"?"on":""} onClick={()=>vm.setTab("files")}><Wrench size={15}/>파일</button>
      <button className={vm.tab==="memory"?"on":""} onClick={()=>vm.setTab("memory")}><BookOpen size={15}/>기억</button>
    </nav>
    {vm.tab==="activity"?<div className="inspector-content">
      <div className="state"><div>AGENT STATUS <em>{vm.working?"RUNNING":"IDLE"}</em></div>
        <section><Bot size={23}/><div>
          <strong>{vm.working?"Pi 실행 중":"대기 중"}</strong>
          <small>{vm.working?"도구·모델 실행 기록 중":"다음 작업을 기다립니다"}</small>
        </div></section>
      </div>
      <h3>세션 사용량 <Zap size={15}/></h3>
      <div className="metrics">
        {[
          ["TOTAL TOKENS",compact((vm.stats.tokens?.input??0)+(vm.stats.tokens?.output??0))],
          ["TOOL CALLS",compact(vm.stats.toolCalls)],
          ["CACHE READ",compact(vm.stats.tokens?.cacheRead)],
          ["MESSAGES",compact(vm.stats.totalMessages)]
        ].map(([name,value])=><div key={name}><small>{name}</small><strong>{value}</strong></div>)}
      </div>
      {!!Object.keys(vm.piStatuses).length&&<section className="pi-observed">
        <h3>Pi 확장 상태</h3>
        {Object.entries(vm.piStatuses).map(([key,value])=>
          <p key={key}><strong>{key}</strong><span>{value}</span></p>)}
      </section>}
      {!!Object.keys(vm.piWidgets).length&&<section className="pi-observed">
        <h3>Pi 단계·작업 위젯</h3>
        {Object.entries(vm.piWidgets).map(([key,lines])=>
          <div key={key}><small>{key}</small><pre>{lines.join("\n")}</pre></div>)}
      </section>}
      <h3>실시간 활동 <Clock3 size={15}/></h3>
      <div className="activity-feed">{vm.logs.length?
        vm.logs.map(log=><div key={log.id}>
          <span className={"event-dot "+log.kind}>{log.kind==="tool"?<Terminal size={13}/>:<Check size={13}/>}</span>
          <p>{log.text}<small>{log.at}</small></p>
        </div>):
        <div className="nothing"><Activity size={25}/><p>아직 실행 기록이 없습니다.</p></div>}
      </div>
    </div>:vm.tab==="config"?<div className="inspector-content">
      <h3>공식 Pi 상태</h3>
      <div className="setting"><small>MODEL</small><strong>{vm.label}</strong>
        <button onClick={()=>void vm.chooseModel()}>모델 변경 <ArrowRight size={13}/></button>
      </div>
      <div className="setting"><small>WORKSPACE</small><code>{vm.configuration?.cwd??"확인 중"}</code></div>
      <div className="setting"><small>TOOL PERMISSIONS</small><strong>{vm.configuration?.actionsEnabled?"Pi 기본 도구":"읽기 전용"}</strong></div>
      <div className="setting"><small>ACTIVE PI TOOLS</small>
        <div className="chips">{(vm.configuration?.tools??[]).map(tool=>
          <span key={tool}><Wrench size={12}/>{tool}</span>)}</div>
      </div>
      <div className="setting"><small>SESSION STORAGE</small><strong>Pi JSONL</strong></div>
      <div className="setting"><small>PI SESSION EXPORT</small>
        <button disabled={vm.working} onClick={()=>
          window.location.assign("/api/sessions/"+encodeURIComponent(vm.id)+"/export")}>
          <Download size={15}/> 원본 Pi 대화 HTML 내보내기
        </button>
      </div>
      <PiNativeControls vm={vm}/>
    </div>:vm.tab==="files"?<WorkspaceFileBrowser/>:vm.tab==="memory"?<MemoryPanel session={vm.id}/>:<div className="inspector-content">
      <h3>Pi 공식 ResourceLoader</h3>
      {!vm.resources?<p className="resource-note">Pi의 실제 도구 및 Skills 정보를 조회 중입니다.</p>:<>
        <div className="setting"><small>등록된 Pi 도구 ({vm.resources.tools.length})</small>
          <div className="resource-items">{vm.resources.tools.map(tool=>
            <div key={tool.name}><strong>{tool.name}</strong><p>{tool.description}</p>
              <small>{vm.resources?.activeTools.includes(tool.name)?"사용 중":tool.exposure??"비활성"}</small>
            </div>)}</div>
        </div>
        <div className="setting"><small>발견된 Skills ({vm.resources.skills.length})</small>
          <div className="resource-items">{vm.resources.skills.length?
            vm.resources.skills.map(skill=>
              <div key={skill.name}><strong>{skill.name}</strong><p>{skill.description}</p></div>):
            <p>Pi 작업 공간에서 발견된 Skill이 없습니다.</p>}
          </div>
        </div>
        <div className="setting"><small>프롬프트 템플릿 ({vm.resources.prompts.length})</small>
          <div className="resource-items">{vm.resources.prompts.map(template=>
            <div key={template.name}><strong>{template.name}</strong><p>{template.description}</p></div>)}</div>
        </div>
        <div className="setting"><small>Pi Extensions ({vm.resources.extensions.length})</small>
          <div className="resource-items">{vm.resources.extensions.map(extension=>
            <div key={extension.path}><strong>{extension.path}</strong>
              <p>{extension.tools.length}개 도구 · {extension.commands.length}개 명령</p></div>)}</div>
        </div>
        <div className="setting"><small>AGENTS·Context 파일 ({vm.resources.contextFiles.length})</small>
          <div className="resource-items">{vm.resources.contextFiles.map(file=>
            <div key={file}><strong>{file}</strong></div>)}</div>
        </div>
        {!!vm.resources.diagnostics.length&&<div className="setting"><small>Pi 리소스 진단</small>
          {vm.resources.diagnostics.map((d,i)=><p key={i}>{d.message}</p>)}
        </div>}
      </>}
    </div>}
    <div className="inspector-footer"><ShieldCheck size={16}/>OFFICIAL PI RUNTIME</div>
    </aside>
  </>;
}
