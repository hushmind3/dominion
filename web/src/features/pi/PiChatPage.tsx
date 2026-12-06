import {useCallback,useEffect,useRef,useState,type FormEvent} from 'react'
import {ArrowUp,Menu,MessageCircle,Paperclip,Settings,Sparkles,Square,TerminalSquare,GitBranch} from 'lucide-react'
import {Button,SelectInput,TextInput,TextArea} from '../../components/Primitives'
import {ConversationSidebarHeader} from '../../components/chat/ConversationSidebarHeader'
import {ConversationRail} from '../../components/chat/ConversationRail'
import {ConversationInput,DraftAttachments,ConversationUsage} from '../../components/chat/ConversationParts'
import {MarkdownMessage} from '../../components/MarkdownMessage'
import {usePiSession} from './usePiSession'
import {defaultCwd,validateCwd,modelsFor,getSessions,ensureSession,piCommand,piRequest,sessionPath,forkSession,textOf,encodeImages,type PiCatalog,type PiSession,type PiMessage,type PiPreset,type PiModelSelection,type PiExtensionRequest,type PiTree} from './client'

type Props={onWorkspace:(cwd:string)=>void;sessionId?:string;sidebarOpen:boolean;setSidebarOpen:(open:boolean)=>void;active:boolean;onSession:(id?:string)=>void;openModels:()=>void;openSettings:()=>void;switchMode:(mode:'chat'|'rooms')=>void}
function Message({message}:{message:PiMessage}){
 if(message.role==='system')return null
 const human=message.role==='user',text=textOf(message),thinking=textOf(message,'thinking')
 const blocks=Array.isArray(message.content)?message.content:[]
 return <article data-message data-role={message.role} className={'chat-turn '+(human?'chat-turn-owner':'chat-turn-assistant')}>
 {!human&&<div className="grid size-9 shrink-0 place-items-center rounded-xl bg-surface-hover"><Sparkles size={17}/></div>}
 <div className="chat-turn-body">{!human&&<div className="chat-turn-byline">{message.toolName||message.model||message.role}</div>}
 {thinking&&<details className="mb-2 rounded-lg border border-divider p-2 text-xs"><summary>추론</summary><div className="whitespace-pre-wrap">{thinking}</div></details>}
 {text&&<div className="chat-turn-text">{human?text:<MarkdownMessage text={text}/>}</div>}
 {blocks.filter(b=>b?.type==='image'&&b.data&&/^image\/(png|jpeg|gif|webp)$/.test(b.mimeType||'')).map((b,i)=><img key={i} className="max-w-full rounded-xl" src={'data:'+b.mimeType+';base64,'+b.data} alt="첨부 이미지"/>)}
 {blocks.filter(b=>b?.type==='toolCall').map((b,i)=><details key={b.id||i} className="rounded-lg border border-divider p-2 text-xs"><summary>{b.name}</summary><pre className="whitespace-pre-wrap break-all">{JSON.stringify(b.arguments,null,2)}</pre></details>)}
 {message.errorMessage&&<p role="alert">{message.errorMessage}</p>}
 {message.usage&&<small className="text-muted">입력 {message.usage.input} · 캐시 읽기 {message.usage.cacheRead} · 출력 {message.usage.output}</small>}
 </div></article>
}
function ExtensionDialog({request,onAnswer}:{request:PiExtensionRequest;onAnswer:(body:Record<string,unknown>)=>Promise<void>}){
 const [value,setValue]=useState(request.prefill||''),[busy,setBusy]=useState(false)
 const send=async(body:Record<string,unknown>)=>{setBusy(true);try{await onAnswer(body)}finally{setBusy(false)}}
 return <section className="mb-3 rounded-xl border border-divider bg-surface p-3 space-y-2" aria-label="Pi 확장 요청"><strong>{request.title||request.method}</strong>{request.message&&<p>{request.message}</p>}
 {request.method==='confirm'?<div className="flex gap-2"><Button disabled={busy} onClick={()=>void send({confirmed:true})}>확인</Button><Button disabled={busy} onClick={()=>void send({confirmed:false})}>거부</Button></div>:request.method==='select'?<div className="flex flex-wrap gap-2">{request.options?.map(o=><Button key={o} disabled={busy} onClick={()=>void send({value:o})}>{o}</Button>)}</div>:['input','editor'].includes(request.method)?<><TextArea value={value} onChange={e=>setValue(e.target.value)} placeholder={request.placeholder}/><Button disabled={busy} onClick={()=>void send({value})}>제출</Button></>:<pre className="whitespace-pre-wrap">{request.lines?.join('\n')}</pre>}
 <Button disabled={busy} variant="ghost" onClick={()=>void send({cancelled:true})}>취소</Button></section>
}
function Tree({nodes,leaf,onSelect}:{nodes:PiTree[];leaf:string|null;onSelect:(id:string)=>void}){
 const items:{node:PiTree;depth:number}[]=[],stack=nodes.map(node=>({node,depth:0})).reverse()
 while(stack.length){const item=stack.pop()!;items.push(item);for(let i=item.node.children.length-1;i>=0;i--)stack.push({node:item.node.children[i],depth:item.depth+1})}
 return <div className="max-h-64 overflow-auto">{items.map(({node,depth})=><button type="button" key={node.entry.id} className="block w-full text-left rounded p-1 hover:bg-surface-hover" style={{paddingLeft:Math.min(depth,12)*8+4}} aria-current={leaf===node.entry.id?'true':undefined} onClick={()=>onSelect(node.entry.id)}>{node.branchPreview?.text||node.entry.type}{leaf===node.entry.id?' ✓':''}</button>)}</div>
}
export function PiChatPage({onWorkspace,sessionId,sidebarOpen,setSidebarOpen,active,onSession,openModels,openSettings,switchMode}:Props){
 const [sessions,setSessions]=useState<PiSession[]>(),[runningIds,setRunningIds]=useState<string[]>([]),[cwd,setCwd]=useState(''),[cwdDraft,setCwdDraft]=useState(''),[catalog,setCatalog]=useState<PiCatalog>()
 const [model,setModel]=useState<PiModelSelection>(),[level,setLevel]=useState(''),[preset,setPreset]=useState<PiPreset>('configured'),[draft,setDraft]=useState(''),[files,setFiles]=useState<File[]>([])
 const [sending,setSending]=useState(false),[treeOpen,setTreeOpen]=useState(false),[commands,setCommands]=useState<{name:string;description?:string}[]>(),[toolList,setToolList]=useState<{name:string;active:boolean;description?:string}[]>(),[showTools,setShowTools]=useState(false)
 const input=useRef<HTMLInputElement>(null),scroll=useRef<HTMLDivElement>(null),selected=useRef(sessionId),busyRef=useRef(false)
 selected.current=sessionId
 const refreshList=useCallback(()=>{void getSessions().then(d=>{setSessions(d.sessions);setRunningIds(d.runningSessionIds)}).catch(()=>{})},[])
 const pi=usePiSession(refreshList)
 const {connect,disconnect,report}=pi
 useEffect(()=>{refreshList();const timer=setInterval(refreshList,10000);return()=>clearInterval(timer)},[refreshList])
 useEffect(()=>{if(sessionId){void connect(sessionId).catch(report)}else disconnect();setCommands(undefined);setShowTools(false);setTreeOpen(false)},[sessionId,connect,disconnect,report])
 useEffect(()=>{let valid=true;void defaultCwd().then(dir=>{if(valid){setCwd(dir);setCwdDraft(dir)}}).catch(report);return()=>{valid=false}},[report])
 const currentCwd=sessionId?pi.snapshot?.info?.cwd:cwd
 useEffect(()=>{onWorkspace(currentCwd||'')},[currentCwd,onWorkspace])
 useEffect(()=>{if(!currentCwd)return;let valid=true;setCatalog(undefined);void modelsFor(currentCwd).then(d=>{if(!valid)return;setCatalog(d);if(!selected.current){setModel(d.defaultModel||undefined);setLevel(d.defaultThinkingLevel||'')}}).catch(report);return()=>{valid=false}},[currentCwd,report])
 const savedModel=pi.snapshot?.context.model
 const nativeModel=pi.state?.model
 const modelProvider=nativeModel?.provider||savedModel?.provider,modelId=nativeModel?.id||savedModel?.modelId
 const savedLevel=pi.state?.thinkingLevel||pi.snapshot?.context.thinkingLevel
 useEffect(()=>{if(sessionId&&modelProvider&&modelId)setModel({provider:modelProvider,modelId});if(sessionId&&savedLevel)setLevel(savedLevel)},[sessionId,modelProvider,modelId,savedLevel])
 useEffect(()=>{if(active&&scroll.current)scroll.current.scrollTop=scroll.current.scrollHeight},[pi.live,pi.snapshot,active])
 const modelKey=model?model.provider+':'+model.modelId:''
 const levels=catalog?.thinkingLevels?.[modelKey]||[]
 const run=async(fn:()=>Promise<void>)=>{try{pi.setError('');await fn()}catch(e){report(e)}}
 const changeModel=(key:string)=>void run(async()=>{const m=catalog?.modelList.find(m=>m.provider+':'+m.id===key);if(!m)return;if(sessionId){await pi.submit(sessionId,{type:'set_model',provider:m.provider,modelId:m.id});await pi.refresh(sessionId)}setModel({provider:m.provider,modelId:m.id});setLevel('')})
 const changeLevel=(value:string)=>void run(async()=>{if(sessionId)await pi.submit(sessionId,{type:'set_thinking_level',level:value});setLevel(value)})
 const send=async(behavior?:'steer'|'followUp')=>{
  if(busyRef.current||(!draft.trim()&&!files.length))return
  busyRef.current=true;setSending(true);let id=sessionId
  const message=draft,images=files
  try{
   if(!id){if(!cwd||!model)throw Error('작업 폴더와 Pi 모델을 선택하세요.');const created=await ensureSession(cwd,model,preset,level);id=created.sessionId;await connect(id);onSession(id);refreshList()}
   if(!behavior&&pi.runningRef.current)throw Error('작업 실행 중에는 방향 수정 또는 후속 요청을 사용하세요.')
   const encoded=await encodeImages(images)
   if(!behavior)pi.markRunning(true)
   await pi.submit(id,{type:'prompt',message,...(encoded.length?{images:encoded}:{}),...(behavior?{streamingBehavior:behavior}:{})})
   setDraft(v=>v===message?'':v);setFiles(v=>v===images?[]:v)
  }catch(e){report(e);if(id)void piRequest<{running:boolean;subagentsActive:boolean}>('/api/agent/'+encodeURIComponent(id)+'/lease','POST',{}).then(d=>pi.markRunning(d.running||d.subagentsActive)).catch(report)}finally{setSending(false);busyRef.current=false}
 }
 const chooseSession=(id?:string)=>{if(sending)return;setDraft('');setFiles([]);onSession(id);if(!id){setModel(catalog?.defaultModel||undefined);setLevel(catalog?.defaultThinkingLevel||'')}}
 const enabled=Boolean(sessionId&&pi.connected&&!sending)
 const snapshot=sessionId?pi.snapshot:undefined
 const running=Boolean(sessionId&&pi.running)
 const messages=snapshot?.context.messages||[]
 const addFiles=(newFiles:File[])=>{const valid=newFiles.filter(f=>/^image\/(png|jpeg|gif|webp)$/.test(f.type));if(valid.length!==newFiles.length)report('현재 Pi 첨부는 이미지 형식만 지원합니다.');setFiles(old=>[...old,...valid])}
 return <div className={'relative grid h-dvh min-h-0 grid-cols-1 grid-rows-[minmax(0,1fr)] bg-surface '+(sidebarOpen?'md:grid-cols-[232px_minmax(0,1fr)]':'md:grid-cols-[56px_minmax(0,1fr)]')}>
 {sidebarOpen&&<aside id="conversation-sidebar" className="flex min-h-0 flex-col overflow-hidden border-r border-divider bg-surface-soft max-md:absolute max-md:inset-y-0 max-md:left-0 max-md:z-30 max-md:w-[232px]">
 <ConversationSidebarHeader mode="chat" sidebarId="conversation-sidebar" onClose={()=>setSidebarOpen(false)} onNew={()=>chooseSession()} onSwitchMode={switchMode}/>
 <div className="min-h-0 flex-1 overflow-auto p-2 space-y-1">{sessions?.map(s=><div key={s.id} className={'flex items-center gap-1 rounded-lg '+(s.id===sessionId?'bg-surface-hover':'')}><Button variant="ghost" className="min-w-0 flex-1 !justify-start" onClick={()=>chooseSession(s.id)}><span className="truncate">{s.name||s.firstMessage||s.id}</span>{runningIds.includes(s.id)&&<span title="실행 중">●</span>}</Button><Button size="sm" variant="ghost" disabled={runningIds.includes(s.id)||sending} aria-label="대화 삭제" onClick={()=>{if(confirm('이 Pi 세션을 삭제할까요?'))void run(async()=>{await piRequest(sessionPath(s.id),'DELETE');if(s.id===sessionId)chooseSession();refreshList()})}}>×</Button></div>)}</div>
 <Button variant="ghost" onClick={openSettings}><Settings size={17}/>설정</Button></aside>}
 {!sidebarOpen&&<ConversationRail sidebarId="conversation-sidebar" onExpand={()=>setSidebarOpen(true)} onNew={()=>chooseSession()} onSwitchMode={switchMode} onSettings={openSettings}/>}
 <div className="flex min-h-0 min-w-0 flex-col">
 <div className="chat-usage-bar conversation-topbar flex-wrap"><Button variant="ghost" size="icon" onClick={()=>setSidebarOpen(!sidebarOpen)}><Menu size={18}/></Button>
 {sessionId&&<><Button variant="ghost" disabled={!enabled||running} onClick={()=>void run(async()=>{const name=prompt('세션 이름',snapshot?.info?.name||'');if(name===null)return;await piRequest(sessionPath(sessionId),'PATCH',{name});await pi.refresh(sessionId);refreshList()})}>이름 변경</Button><Button variant="ghost" disabled={!enabled||!snapshot||snapshot.info?.transient} onClick={()=>void run(async()=>{const d=await forkSession(sessionId);chooseSession(d.sessionId);refreshList()})}>분기</Button><Button variant="ghost" disabled={!enabled||running} onClick={()=>void run(async()=>{await pi.submit(sessionId,{type:'compact'});await pi.refresh(sessionId)})}>압축</Button><Button variant="ghost" disabled={!snapshot} onClick={()=>setTreeOpen(v=>!v)}><GitBranch size={16}/>트리</Button></>}
 <span className="conversation-topbar-spacer"/>{snapshot&&<ConversationUsage total={snapshot.stats.tokens.total}><div>입력 {snapshot.stats.tokens.input} · 출력 {snapshot.stats.tokens.output}</div><div>캐시 읽기 {snapshot.stats.tokens.cacheRead} · 쓰기 {snapshot.stats.tokens.cacheWrite}</div></ConversationUsage>}</div>
 {treeOpen&&snapshot&&<div className="border-b border-divider p-3"><Tree nodes={snapshot.tree} leaf={snapshot.leafId} onSelect={id=>{if(!running&&enabled&&sessionId&&confirm('이 기록 위치로 이동할까요?'))void run(async()=>{await pi.submit(sessionId,{type:'navigate_tree',targetId:id});await pi.refresh(sessionId)})}}/></div>}
 <div ref={scroll} data-chat-scroll className="min-h-0 flex-1 overflow-y-auto">{!sessionId&&!messages.length?<div className="chat-welcome mx-auto flex min-h-full flex-col items-center justify-center px-5 py-12 text-center"><div className="chat-welcome-mark"><MessageCircle size={30}/></div><h1 className="chat-welcome-title">무엇을 도와드릴까요?</h1><p className="chat-welcome-desc">Pi 에이전트와 대화를 시작하세요.</p>{!model&&<Button onClick={openModels}>모델 연결</Button>}</div>:<div className="chat-transcript mx-auto flex min-h-full w-full max-w-[860px] flex-col gap-6 px-6 py-7">{messages.map((m,i)=><Message key={snapshot?.context.entryIds[i]||i} message={m}/>)}{sessionId&&pi.live&&<Message message={pi.live}/>}
 {sessionId&&pi.tools.map(t=><details key={t.id} className="rounded-lg border border-divider p-2 text-xs"><summary><TerminalSquare size={14} className="inline"/> {t.name} · {t.state}</summary>{t.result!==undefined&&<pre className="max-h-64 overflow-auto whitespace-pre-wrap">{JSON.stringify(t.result,null,2)}</pre>}</details>)}</div>}</div>
 <div className="conversation-composer-wrap sticky bottom-0 z-10"><div className="mx-auto w-full max-w-[860px]">
 {pi.error&&<p role="alert" className="rounded-xl bg-rose-50 p-3 text-sm text-rose-700">{pi.error}</p>}
 {sessionId&&pi.notice&&<p role="status">{pi.notice}</p>}
 {sessionId&&!pi.connected&&<p role="status">Pi 세션 연결 중</p>}
 {sessionId&&pi.requests.map(req=><ExtensionDialog key={req.id} request={req} onAnswer={async body=>{await run(async()=>{await pi.submit(sessionId,{type:'extension_ui_response',id:req.id,...body})})}}/>)}
 {sessionId&&Object.entries(pi.widgets).filter(([,w])=>w.placement==='aboveEditor').map(([key,w])=><pre key={key} className="text-xs whitespace-pre-wrap">{w.lines.join('\n')}</pre>)}
 {sessionId&&[...pi.queue.steering,...pi.queue.followUp].length>0&&<div className="text-xs">{pi.queue.steering.map((s,i)=><p key={'s'+i}>방향 수정: {s}</p>)}{pi.queue.followUp.map((s,i)=><p key={'f'+i}>후속 요청: {s}</p>)}<Button disabled={!enabled} onClick={()=>void run(async()=>{const d=await piCommand<{steering:string[];followUp:string[]}>(sessionId,{type:'clear_queue'});setDraft(v=>[v,...d.steering,...d.followUp].filter(Boolean).join('\n'))})}>대기 메시지 회수</Button></div>}
 <form className="conversation-composer" onSubmit={(e:FormEvent)=>{e.preventDefault();void send()}}>
 <div className="chat-execution-mode flex-wrap">
 {!sessionId?<><SelectInput aria-label="Pi 도구 사용" value={preset} onChange={e=>setPreset(e.target.value as PiPreset)}><option value="configured">Pi 설정 도구 사용</option><option value="none">도구 없이 대화</option></SelectInput><TextInput aria-label="작업 폴더" value={cwdDraft} onChange={e=>setCwdDraft(e.target.value)}/><Button disabled={sending||!cwdDraft.trim()} onClick={()=>void run(async()=>{const dir=await validateCwd(cwdDraft);setCwd(dir);setCwdDraft(dir)})}>폴더 선택</Button></>:<span className="text-xs break-all">{currentCwd}</span>}
 <SelectInput aria-label="Pi 모델" value={modelKey} disabled={sending||running||!catalog} onChange={e=>changeModel(e.target.value)}><option value="">모델 선택</option>{catalog?.modelList.map(m=><option key={m.provider+':'+m.id} value={m.provider+':'+m.id}>{m.providerName||m.provider} · {m.name}</option>)}</SelectInput>
 {levels.length>0&&<SelectInput aria-label="Pi 추론 수준" value={level} disabled={running||sending} onChange={e=>changeLevel(e.target.value)}><option value="">Pi 기본값</option>{levels.map(l=><option key={l} value={l}>{l}</option>)}</SelectInput>}
 {sessionId&&<Button disabled={!enabled||running} onClick={()=>void run(async()=>{const data=await piCommand<{name:string;active:boolean;description?:string}[]>(sessionId,{type:'get_tools'});setToolList(data);setShowTools(v=>!v)})}>도구 목록</Button>}
 {sessionId&&<Button disabled={!enabled||running} onClick={()=>void run(async()=>{const data=await piCommand<{commands:{name:string;description?:string}[]}|{name:string;description?:string}[]>(sessionId,{type:'get_commands'});setCommands(Array.isArray(data)?data:data.commands)})}>명령어</Button>}
 </div>
 {showTools&&<div className="max-h-40 overflow-auto text-xs">{toolList?.map(t=><p key={t.name}>{t.active?'●':'○'} {t.name} · {t.description}</p>)}</div>}
 {commands&&<div className="max-h-40 overflow-auto text-xs">{commands.map(c=><Button key={c.name} size="sm" variant="ghost" onClick={()=>{setDraft('/'+c.name+' ');setCommands(undefined)}}>/{c.name}</Button>)}</div>}
 <DraftAttachments files={files} disabled={sending} onRemove={(_,i)=>setFiles(old=>old.filter((_,j)=>i!==j))}/>
 <ConversationInput aria-label="메시지" value={draft} placeholder="Pi에 메시지 보내기" onChange={e=>setDraft(e.target.value)} onKeyDown={e=>{if(e.key==='Enter'&&!e.shiftKey&&!e.nativeEvent.isComposing){e.preventDefault();void send(running?'steer':undefined)}}}/>
 <div className="flex items-center gap-2 justify-end"><input ref={input} type="file" multiple accept="image/png,image/jpeg,image/gif,image/webp" hidden onChange={e=>{addFiles(Array.from(e.target.files||[]));e.target.value=''}}/><Button variant="ghost" size="icon" aria-label="이미지 첨부" onClick={()=>input.current?.click()}><Paperclip size={17}/></Button>
 {running&&sessionId?<><Button disabled={!enabled||!draft.trim()&&!files.length} onClick={()=>void send('steer')}>방향 수정</Button><Button disabled={!enabled||!draft.trim()&&!files.length} onClick={()=>void send('followUp')}>후속 요청</Button><Button disabled={!enabled} onClick={()=>void run(async()=>{await pi.submit(sessionId,{type:'abort'});await pi.refresh(sessionId)})}><Square size={14}/>중지</Button></>:<Button variant="primary" type="submit" disabled={sending||(!draft.trim()&&!files.length)||(!sessionId&&!model)||(Boolean(sessionId)&&!pi.connected)} aria-label="보내기"><ArrowUp size={17}/></Button>}</div>
 </form>{sessionId&&Object.entries(pi.widgets).filter(([,w])=>w.placement==='belowEditor').map(([key,w])=><pre key={key} className="text-xs whitespace-pre-wrap">{w.lines.join('\n')}</pre>)}{sessionId&&Object.entries(pi.statuses).map(([key,value])=><span key={key} className="mr-2 text-xs">{value}</span>)}
 </div></div></div></div>
}
