import {randomUUID} from "node:crypto";

// Browser transport for Pi's published ExtensionUIContext. Plan Mode and
// Subagent own the workflow/permission decisions; this only shows Pi dialogs.
export function createPiUiBridge({timeoutMs=120000}={}){
  const pending=new Map(),listeners=new Set(),widgets=new Map(),statuses=new Map();
  let editorText="",closed=false;
  const emit=event=>{for(const listener of listeners){try{listener(event)}catch(error){console.error("Pi UI listener",error)}}};
  function request(kind,title,data={},options={}){
    if(closed)return Promise.resolve(kind==="confirm"?false:undefined);
    const id=randomUUID(),timeout=Number(options.timeout)||timeoutMs;
    return new Promise(resolve=>{
      const finish=answer=>{
        const row=pending.get(id);if(!row)return;
        pending.delete(id);clearTimeout(row.timer);
        row.signal?.removeEventListener("abort",row.cancel);
        emit({type:"ui_closed",requestId:id});
        resolve(answer);
      };
      const cancel=()=>finish(kind==="confirm"?false:undefined);
      const timer=setTimeout(cancel,Math.max(1000,Math.min(timeout,300000)));
      const row={id,kind,title,...data,timer,signal:options.signal,cancel,finish};
      pending.set(id,row);
      options.signal?.addEventListener("abort",cancel,{once:true});
      emit({type:"ui_request",requestId:id,kind,title,...data});
      if(options.signal?.aborted)cancel();
    });
  }
  function resolveRequest(requestId,answer){
    const row=pending.get(requestId);
    if(!row)return false;
    if(row.kind==="confirm"&&typeof answer!=="boolean")return false;
    if(row.kind==="select"&&answer!==null&&(typeof answer!=="string"||!row.options.includes(answer)))return false;
    if(["input","editor"].includes(row.kind)&&answer!==null&&typeof answer!=="string")return false;
    if(typeof answer==="string"&&answer.length>16384)return false;
    row.finish(answer===null?undefined:answer);return true;
  }
  function snapshot(){
    return [...pending.values()].map(({id,kind,title,message,options,placeholder,prefill})=>
      ({requestId:id,kind,title,message,options,placeholder,prefill}));
  }
  const theme={fg:(_color,value)=>String(value),bold:value=>String(value),
    strikethrough:value=>String(value)};
  const ui={
    theme,
    select:(title,options,opts)=>request("select",title,{options},opts),
    confirm:(title,message,opts)=>request("confirm",title,{message},opts),
    input:(title,placeholder,opts)=>request("input",title,{placeholder},opts),
    editor:(title,prefill)=>request("editor",title,{prefill}),
    notify:(message,kind="info")=>emit({type:"ui_notification",message,kind}),
    onTerminalInput:()=>()=>{},
    setStatus:(key,text)=>{if(text===undefined)statuses.delete(key);else statuses.set(key,text);
      emit({type:"ui_status",key,text:text??null});},
    setWorkingMessage:message=>emit({type:"ui_working",message:message??null}),
    setWorkingVisible:()=>{},
    setWorkingIndicator:()=>{},
    setHiddenThinkingLabel:()=>{},
    setWidget:(key,content)=>{if(content===undefined)widgets.delete(key);
      else if(Array.isArray(content))widgets.set(key,content);
      emit({type:"ui_widget",key,lines:widgets.get(key)??null});},
    setFooter:()=>{},setHeader:()=>{},setTitle:()=>{},
    custom:async()=>undefined,
    pasteToEditor:text=>{editorText+=text;emit({type:"ui_editor",text:editorText})},
    setEditorText:text=>{editorText=text;emit({type:"ui_editor",text})},
    getEditorText:()=>editorText,
    addAutocompleteProvider:()=>{},setEditorComponent:()=>{},getEditorComponent:()=>undefined,
    getAllThemes:()=>[],getTheme:()=>undefined,
    setTheme:()=>({success:false,error:"Theme is managed by DOMINION React"}),
    getToolsExpanded:()=>false,setToolsExpanded:()=>{}
  };
  function close(){
    closed=true;
    for(const row of [...pending.values()])row.finish(row.kind==="confirm"?false:undefined);
    listeners.clear();widgets.clear();statuses.clear();
  }
  return {ui,snapshot,resolveRequest,subscribe:fn=>{listeners.add(fn);return ()=>listeners.delete(fn)},
    status:()=>Object.fromEntries(statuses),widgets:()=>Object.fromEntries(widgets),close};
}
