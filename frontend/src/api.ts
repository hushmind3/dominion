export type Role="user"|"assistant"|"tool";
export type PiMessage={id:number;role:Role;text:string;tool?:string|null;error?:boolean;stopReason?:string|null;calls?:{id:string;name:string;arguments:unknown}[]};
export type Stats={tokens?:{input?:number;output?:number;cacheRead?:number;cacheWrite?:number;total?:number};toolCalls?:number;toolResults?:number;totalMessages?:number;sessionId?:string;contextUsage?:{tokens:number|null;contextWindow:number;percent:number|null}};
export type Transcript={session:string;messages:PiMessage[];running:boolean;stats:Stats};
export type AgentConfig={provider:string|null;model:string|null;thinking:string;thinkingLevels?:string[];tools:string[];cwd:string;actionsEnabled:boolean};
export type SessionTree={nodes:{id:string;parentId:string|null;type:string;timestamp:string;label:string|null;depth:number}[];leafId:string|null;truncated:boolean};
export type Model={provider:string;id:string;name:string};
export type PiResources={
  activeTools:string[];
  tools:{name:string;description?:string;exposure?:string|null}[];
  skills:{name:string;description?:string;location?:string|null}[];
  prompts:{name:string;description?:string}[];
  extensions:{path:string;tools:string[];commands:string[]}[];
  contextFiles:string[];
  diagnostics:{message:string;source?:string|null}[];
};
export type PiDialog={requestId:string;kind:"confirm"|"select"|"input"|"editor";title:string;
  message?:string;options?:string[];placeholder?:string;prefill?:string};
export type PiUiState={requests:PiDialog[];statuses:Record<string,string>;widgets:Record<string,string[]>};
export type PiQueue={steering:string[];followUp:string[];count:number};
export type PiEvent={type:string;session:string;delta?:string;tool?:string;isError?:boolean;
  steering?:string[];followUp?:string[];
  requestId?:string;kind?:string;title?:string;message?:string;options?:string[];
  placeholder?:string;prefill?:string;key?:string;text?:string|null;lines?:string[]|null};
export async function api<T>(path:string,options?:RequestInit):Promise<T>{
  const response=await fetch(path,options);
  let data:{error?:string};
  try{data=await response.json();}catch{throw Error("서버 응답을 읽을 수 없습니다");}
  if(!response.ok)throw Error(data.error??"HTTP "+response.status);
  return data as T;
}
export function post<T>(path:string,value:Record<string,unknown>={}):Promise<T>{
  return api<T>(path,{method:"POST",headers:{"content-type":"application/json"},body:JSON.stringify(value)});
}
export function events(id:string,onEvent:(event:PiEvent)=>void,onOffline:()=>void,onOnline?:()=>void){
  const stream=new EventSource("/api/sessions/"+encodeURIComponent(id)+"/events");
  stream.addEventListener("pi",event=>{try{onEvent(JSON.parse((event as MessageEvent).data));}catch{/* event-only */}});
  stream.onerror=onOffline;
  stream.onopen=()=>onOnline?.();
  return ()=>stream.close();
}
export function compact(n?:number){
  return n==null?"—":new Intl.NumberFormat("ko-KR",{notation:"compact",maximumFractionDigits:1}).format(n);
}
