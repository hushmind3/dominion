const select=selector=>document.querySelector(selector);
const messages=select("#messages"),empty=select("#empty"),activity=select("#activity");
const submit=select("#send"),prompt=select("#prompt"),sessions=select("#session-list");
let current=localStorage.getItem("dominion.session")||"general";
let busy=false;
let watcher=null;
let renderTimer=null;

async function api(path,options){
  const response=await fetch(path,options);
  let data;
  try{data=await response.json();}catch{throw Error("서버 응답 형식을 읽을 수 없습니다.");}
  if(!response.ok)throw Error(data.error||data.reason||"요청 실패");
  return data;
}
function message(role,text){
  const card=document.createElement("article");
  card.className="message "+(role==="user"?"user":"assistant");
  const avatar=document.createElement("span");avatar.className="avatar";
  avatar.textContent=role==="user"?"●":"◈";
  const body=document.createElement("div");body.className="message-body";
  const label=document.createElement("div");label.className="message-label";
  label.textContent=role==="user"?"나":"DOMINION · Pi";
  const content=document.createElement("div");content.className="message-content";
  content.textContent=text;
  body.append(label,content);card.append(avatar,body);return card;
}
function showStatus(value){
  activity.textContent=value;
}
async function load(){
  try{
    const history=await api("/api/sessions/"+encodeURIComponent(current)+"/messages");
    const items=history.items??[];
    messages.replaceChildren();
    for(const entry of items)for(const m of entry.messages??[]){
      if(m.content?.trim())messages.append(message(m.role,m.content));
    }
    empty.hidden=messages.children.length>0;
    if(messages.children.length)select("#conversation").scrollTop=select("#conversation").scrollHeight;
  }catch(error){showStatus(error.message);}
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
  watcher=new EventSource("/api/sessions/"+encodeURIComponent(current)+"/events");
  watcher.addEventListener("state",event=>{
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
  select("#room-label").textContent=id;
  await Promise.all([load(),refreshSessions()]);
  watch();
}
async function send(text){
  if(busy||!text?.trim())return;
  busy=true;submit.disabled=true;
  showStatus("Pi Durable · 실행 중");
  empty.hidden=true;
  messages.append(message("user",text.trim()));
  select("#conversation").scrollTop=select("#conversation").scrollHeight;
  try{
    const result=await api("/api/sessions/"+encodeURIComponent(current)+"/messages",{
      method:"POST",headers:{"content-type":"application/json"},
      body:JSON.stringify({text,requestId:crypto.randomUUID()})
    });
    if(result.answer)messages.append(message("assistant",result.answer));
    showStatus("완료 · Pi SQLite에 기록됨");
    await Promise.all([load(),refreshSessions()]);
  }catch(error){
    messages.append(message("assistant","실행 실패: "+error.message));
    showStatus("실행 오류");
  }finally{
    busy=false;submit.disabled=false;prompt.focus();
  }
}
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
