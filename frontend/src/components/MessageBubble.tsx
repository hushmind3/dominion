import {useState} from "react";
import {ChevronDown,ChevronRight,Terminal,Wrench} from "lucide-react";
import type {PiMessage} from "../api";
import {Brand} from "./Brand";
export function MessageBubble({item}:{item:PiMessage}){
  const [expanded,setExpanded]=useState(false);
  if(item.role==="tool")return <div className="tool-receipt">
    <button onClick={()=>setExpanded(v=>!v)}>
      <Terminal size={14}/><span>{item.tool??"Pi 도구"}</span>
      <em>{item.error?"실패":"실행 기록"}</em>
      {expanded?<ChevronDown size={14}/>:<ChevronRight size={14}/>}
    </button>
    {expanded&&<pre>{item.text||"출력 없음"}</pre>}
  </div>;
  const user=item.role==="user";
  return <article className="chat-row">
    <div className={"avatar "+(user?"human":"pi")}>{user?"나":<Brand/>}</div>
    <div className="chat-body"><strong className={user?"speaker user":"speaker"}>
      {user?"YOU":"DOMINION / PI"}</strong>
      <div className="chat-text">{item.text||((item.calls?.length??0)>0?"도구 실행 요청":"")}</div>
      {!!item.calls?.length&&<div className="chips">{item.calls.map(call=>
        <span key={call.id}><Wrench size={12}/>{call.name}</span>)}</div>}
    </div>
  </article>;
}
