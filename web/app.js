const select=selector=>document.querySelector(selector);
const messages=select("#messages"),empty=select("#empty"),activity=select("#activity");
const submit=select("#send"),prompt=select("#prompt"),sessions=select("#session-list");
let current=localStorage.getItem("dominion.session")||"general";
let busy=false;
let runningSession=null;
let watcher=null;
let renderTimer=null;

async function api(path,options){
  const response=await fetch(path,options);
  let data;
  try{data=await response.json();}catch{throw Error("서버 응답 형식을 읽을 수 없습니다.");}
  if(!response.ok){
    const error=new Error(data.error||data.reason||data.status||"요청 실패");
    error.detail=data;
    throw error;
  }
  return data;
}
function message(role,text,tool="",isError=false){
  const card=document.createElement("article");
  card.className="message "+(role==="user"?"user":role==="tool"?"tool":"assistant");
  const avatar=document.createElement("span");avatar.className="avatar";
  avatar.textContent=role==="user"?"●":role==="tool"?"⚙":"◈";
  const body=document.createElement("div");body.className="message-body";
  const label=document.createElement("div");label.className="message-label";
  label.textContent=role==="user"?"나":role==="tool"?
    "Pi 실행 기록"+(tool?" · "+tool:"")+(isError?" · 실패":""):"DOMINION · Pi";
  const content=document.createElement("div");content.className="message-content";
  content.textContent=text;
  body.append(label,content);card.append(avatar,body);return card;
}
function showStatus(value){
  activity.textContent=value;
}

async function refreshApprovals(){
  const panel=select("#approvals"),items=select("#approval-items");
  try{
    const result=await api("/api/approvals");
    const pending=(result.pending??[]).filter(item=>item.session===current);
    panel.hidden=pending.length===0;
    const known=new Set(pending.map(item=>item.id));
    for(const existing of [...items.children]){
      if(!known.has(existing.dataset.approvalId))existing.remove();
    }
    for(const item of pending){
      if([...items.children].some(child=>child.dataset.approvalId===item.id))continue;
      const card=document.createElement("div");
      card.className="approval-item";card.dataset.approvalId=item.id;
      const heading=document.createElement("strong");
      heading.textContent="Pi 도구 실행 요청 · "+item.tool;
      const args=document.createElement("pre");args.textContent=item.argumentsText;
      const actions=document.createElement("div");actions.className="approval-actions";
      const reject=document.createElement("button");reject.textContent="거절";
      const allow=document.createElement("button");allow.textContent="1회 승인";allow.className="allow";
      for(const [button,approved] of [[reject,false],[allow,true]]){
        button.type="button";
        button.addEventListener("click",async()=>{
          reject.disabled=true;allow.disabled=true;
          try{
            await api("/api/approvals/"+encodeURIComponent(item.id),{
              method:"POST",headers:{"content-type":"application/json"},
              body:JSON.stringify({allow:approved})
            });
            card.remove();
            showStatus(approved?"승인했습니다 · Pi 도구 실행 중":"도구 실행을 거절했습니다");
          }catch(error){
            showStatus(error.message);
          }finally{await refreshApprovals();}
        });
      }
      actions.append(reject,allow);card.append(heading,args,actions);items.append(card);
    }
  }catch(error){showStatus("승인 목록 오류: "+error.message);}
}
async function load(){
  const session=current;
  try{
    const history=await api("/api/sessions/"+encodeURIComponent(session)+"/messages");
    // A delayed response for another session must not overwrite this screen.
    if(session!==current)return;
    const items=history.items??[];
    messages.replaceChildren();
    for(const entry of items)for(const m of entry.messages??[]){
      if(m.content?.trim())messages.append(message(m.role,m.content,m.tool,m.isError));
    }
    empty.hidden=messages.children.length>0;
    if(messages.children.length)select("#conversation").scrollTop=select("#conversation").scrollHeight;
  }catch(error){if(session===current)showStatus(error.message);}
}
async function inspectMemories(){
  const session=current;
  const panel=select("#memory-panel");
  const list=select("#memory-items");
  panel.hidden=false;list.replaceChildren();
  try{
    const memories=await api("/api/sessions/"+encodeURIComponent(session)+"/memories");
    if(session!==current)return;
    if(!(memories.items??[]).length){
      const empty=document.createElement("div");empty.className="memory-item";
      empty.textContent="저장된 기억이 없습니다.";
      list.append(empty);return;
    }
    for(const item of [...memories.items].reverse()){
      const block=document.createElement("div");block.className="memory-item";
      const text=document.createElement("span");text.textContent=item.text;
      const meta=document.createElement("small");meta.textContent="ID "+item.id;
      block.append(text,meta);list.append(block);
    }
  }catch(error){
    if(session!==current)return;
    const msg=document.createElement("div");msg.className="memory-item";
    msg.textContent="기억 조회 실패: "+error.message;list.append(msg);
  }
}
async function refreshSessions(){
  const list=await api("/api/sessions");
  const unique=[...new Set([current,...(list.sessions??[])])];
  sessions.replaceChildren();
  for(const id of unique){
    const button=document.createElement("button");button.className="session"+(current===id?" active":"");
    button.textContent="◌   "+id;
    button.addEventListener("click",()=>void switchSession(id));
    sessions.append(button);
  }
}
function watch(){
  watcher?.close();watcher=null;
  const session=current;
  watcher=new EventSource("/api/sessions/"+encodeURIComponent(session)+"/events");
  watcher.addEventListener("state",event=>{
    if(session!==current)return;
    try{
      const state=JSON.parse(event.data);
      const live=state?.docs?.["pi.live"];
      if(live?.generation||live?.run)showStatus("Pi 실행 중 · 진행 상황 기록 중");
      if(!busy){
        clearTimeout(renderTimer);
        renderTimer=setTimeout(()=>void load(),250);
      }
    }catch{ /* Keep the current transcript when a progress frame is incomplete. */ }
  });
}
async function switchSession(id){
  if(!/^[a-zA-Z0-9_-]{1,64}$/.test(id))return;
  current=id;localStorage.setItem("dominion.session",id);
  select("#memory-panel").hidden=true;
  select("#room-label").textContent=id;
  await Promise.all([load(),refreshSessions(),refreshApprovals()]);
  watch();
}
function requestedChecks(){
  const path=select("#verify-path").value.trim();
  if(!path)return [];
  const kind=select("#verify-kind").value;
  const content=select("#verify-contains").value;
  if(kind==="fileContains"&&!content.trim())throw new Error("내용 검증을 선택했다면 포함 문구를 입력하세요");
  if(kind==="jsonFieldEquals"){
    const field=select("#verify-field").value.trim();
    if(!field)throw new Error("JSON 필드명을 입력하세요");
    let equals;
    try{equals=JSON.parse(content);}catch{throw new Error("JSON 비교 값은 JSON 형식으로 입력하세요. 예: \"pi-durable\" 또는 1");}
    return [{kind,path,field,equals}];
  }
  return [{kind,path,...(kind==="fileContains"?{contains:content}:{})}];
}
async function send(text){
  if(busy||!text?.trim())return;
  let checks;
  try{checks=requestedChecks();}catch(error){showStatus(error.message);return;}
  const targetSession=current;
  busy=true;runningSession=targetSession;submit.disabled=true;
  select("#abort").hidden=false;
  showStatus("Pi Durable · 실행 중");
  empty.hidden=true;
  messages.append(message("user",text.trim()));
  select("#conversation").scrollTop=select("#conversation").scrollHeight;
  try{
    const result=await api("/api/sessions/"+encodeURIComponent(targetSession)+"/messages",{
      method:"POST",headers:{"content-type":"application/json"},
      body:JSON.stringify({text,checks,requestId:crypto.randomUUID()})
    });
    if(targetSession!==current)return;
    if(result.answer)messages.append(message("assistant",result.answer));
    showStatus(result.verified===true?"실제 산출물 검증 성공 · Pi 실행 기록 저장":
      "Pi 응답 완료 · 산출물 검증 미설정");
    await Promise.all([load(),refreshSessions()]);
  }catch(error){
    if(targetSession!==current)return;
    if(error.detail?.status==="verification_failed"){
      const details=(error.detail.checkResults??[]).filter(item=>!item.ok)
        .map(item=>item.path+" ("+(item.error??item.kind+" 불일치")+")").join("\n");
      messages.append(message("assistant",
        "⚠ Pi는 답변을 생성했지만 실제 파일 검증은 실패했습니다.\n"+details+
        (error.detail.answer?"\n\n모델 답변: "+error.detail.answer:"")));
      showStatus("산출물 검증 실패 · 작업 미완료");
    }else{
      messages.append(message("assistant","실행 실패: "+error.message));
      showStatus("실행 오류");
    }
  }finally{
    busy=false;runningSession=null;submit.disabled=false;select("#abort").hidden=true;prompt.focus();
  }
}
function syncVerificationFields(){
  const kind=select("#verify-kind").value;
  select("#verify-field").hidden=kind!=="jsonFieldEquals";
  select("#verify-contains").hidden=!["jsonFieldEquals","fileContains"].includes(kind);
}
select("#verify-kind").addEventListener("change",syncVerificationFields);
syncVerificationFields();
select("#composer").addEventListener("submit",event=>{
  event.preventDefault();const text=prompt.value;
  if(!text.trim())return;
  prompt.value="";void send(text);
});
prompt.addEventListener("keydown",event=>{
  if(event.key==="Enter"&&!event.shiftKey){
    event.preventDefault();select("#composer").requestSubmit();
  }
});
select("#abort").addEventListener("click",async()=>{
  if(!runningSession)return;
  const stop=select("#abort");stop.disabled=true;
  showStatus("Pi 실행 취소 요청 중…");
  try{
    await api("/api/sessions/"+encodeURIComponent(runningSession)+"/abort",{method:"POST"});
    showStatus("Pi 하위 작업까지 취소했습니다");
  }catch(error){showStatus("실행 취소 오류: "+error.message);}
  finally{stop.disabled=false;}
});
select("#memory-open").addEventListener("click",()=>void inspectMemories());
select("#memory-close").addEventListener("click",()=>{
  select("#memory-panel").hidden=true;
});
select("#new-session").addEventListener("click",()=>{
  const id=window.prompt("새 세션 이름 (영문, 숫자, - 또는 _)","session-"+Date.now());
  if(id)void switchSession(id.trim());
});
for(const button of document.querySelectorAll("[data-prompt]")){
  button.addEventListener("click",()=>{prompt.value=button.dataset.prompt;prompt.focus();});
}
try{
  const health=await api("/api/health");
  select("#model-pill").textContent=health.provider+" / "+health.model+" · "+health.mode;
  showStatus("Pi Durable "+health.runtime);
}catch(error){showStatus(error.message);}
await switchSession(current);
setInterval(()=>void refreshApprovals(),1000);
