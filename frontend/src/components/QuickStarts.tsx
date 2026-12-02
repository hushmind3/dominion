import {ArrowRight,FileCode2,GitBranch,ShieldCheck,Wrench} from "lucide-react";
import {Brand} from "./Brand";
const suggestions=[
  {icon:FileCode2,name:"코드베이스 분석",desc:"현재 구조와 의존성을 확인",prompt:"현재 프로젝트 소스를 직접 읽고 구조·주요 모듈·문제점을 근거와 함께 분석해주세요."},
  {icon:Wrench,name:"실제 코드 수정",desc:"구현과 검증까지 수행",prompt:"현재 작업 공간의 중요한 결함을 하나 찾아 실제 코드로 수정하고 실행 가능한 검증 결과를 보고해주세요."},
  {icon:ShieldCheck,name:"테스트 및 검증",desc:"실제 산출물로 확인",prompt:"현재 프로젝트에서 실행 가능한 테스트를 찾아 실행하고 통과·실패·실행 불가 항목을 구분해 보고해주세요."},
  {icon:GitBranch,name:"다음 작업 이어가기",desc:"기존 작업 맥락 유지",prompt:"AGENTS.md와 docs/HANDOFF.md 및 실제 소스를 읽고 이전 개발의 미완료 항목 중 최우선 과제를 이어서 진행해주세요."}
];
export function QuickStarts({onSelect,templates=[],showWorkflows=false}:{
  onSelect:(value:string)=>void;
  templates:{name:string;description?:string}[];
  showWorkflows:boolean;
}){
  const available=showWorkflows&&templates.length?
    templates.slice(0,4).map(template=>({
      icon:GitBranch,name:"/"+template.name,desc:template.description??"Pi 공식 템플릿",
      prompt:"/"+template.name+" "
    })):suggestions;
  return <div className="welcome">
    <div className="welcome-logo"><Brand size={64}/></div>
    <small>YOUR WORKSPACE IS READY</small><h2>무엇을 만들어 볼까요?</h2>
    <p>순정 Pi가 프로젝트를 분석하고 도구를 사용합니다.<br/>실제 실행 결과는 공식 Pi 세션에 저장됩니다.</p>
    <div className="suggestions">{available.map(s=>
      <button key={s.name} onClick={()=>onSelect(s.prompt)}>
        <s.icon size={20}/><strong>{s.name}</strong><small>{s.desc}</small><ArrowRight size={16}/>
      </button>
    )}</div>
    <p className="welcome-note"><ShieldCheck size={13}/> Pi 원본의 도구·세션·컨텍스트를 사용합니다.</p>
  </div>;
}
