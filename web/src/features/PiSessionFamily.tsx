import {useEffect,useState} from 'react'
import {Button,TextInput,TextArea} from '../components/Primitives'
import {ConversationSidebarHeader} from '../components/chat/ConversationSidebarHeader'
import {ConversationRail} from '../components/chat/ConversationRail'
import {Notice,Panel} from '../components/UI'
import {piApi,piCommand} from '../pi-web'
import {Hash,Menu,UsersRound,Plus} from 'lucide-react'
type Relation={kind:'fork';originSessionId?:string}|{kind:'side';parentSessionId:string}|{kind:'subagent';parentSessionId:string;profile:string;description:string;status:string}
type Session={id:string;name?:string;firstMessage:string;cwd:string;relation?:Relation;transient?:boolean}
type Summary={sessions:Session[];runningSessionIds:string[];awaitingInputSessionIds:string[]}
type Props={sidebarOpen:boolean;setSidebarOpen:(v:boolean|((old:boolean)=>boolean))=>void;openSession:(id:string)=>void;openSettings:()=>void;switchMode:(mode:'chat'|'rooms')=>void;active?:boolean}
const parent=(s:Session)=>s.relation?.kind==='side'||s.relation?.kind==='subagent'?s.relation.parentSessionId:undefined
const label=(s:Session)=>s.name||s.firstMessage||'새 세션'
export function PiSessionFamily({sidebarOpen:showList,setSidebarOpen:setShowList,openSession,openSettings,switchMode,active=true}:Props){
 const [data,setData]=useState<Summary>(),[selected,setSelected]=useState(''),[query,setQuery]=useState(''),[error,setError]=useState(''),[busy,setBusy]=useState(false),[draft,setDraft]=useState<Record<string,string>>({})
 const load=async()=>setData(await piApi('/api/sessions?summary=1'))
 useEffect(()=>{if(!active)return;let live=true;const poll=async()=>{try{const next=await piApi('/api/sessions?summary=1');if(live){setData(next);setError('')}}catch(e){if(live)setError((e as Error).message)}};void poll();const timer=setInterval(poll,4000);return()=>{live=false;clearInterval(timer)}},[active])
 const sessions=data?.sessions||[]
 const roots=sessions.filter(s=>!parent(s)||!sessions.some(p=>p.id===parent(s)))
 const root=roots.find(s=>s.id===selected)||roots[0]
 const family=root?sessions.filter(s=>{let node:Session|undefined=s;const seen=new Set<string>();while(node&&!seen.has(node.id)){if(node.id===root.id)return true;seen.add(node.id);const p=parent(node);node=sessions.find(item=>item.id===p)}return false}):[]
 const running=(id:string)=>data?.runningSessionIds.includes(id)||false
 const side=async()=>{if(!root||root.transient||busy)return;setBusy(true);setError('');try{const d=await piApi('/api/sessions/'+encodeURIComponent(root.id)+'/fork','POST',{side:true});await load();openSession(d.sessionId)}catch(e){setError((e as Error).message)}finally{setBusy(false)}}
 const control=async(s:Session,action:'steer'|'abort')=>{if(busy)return;const message=draft[s.id]?.trim();if(action==='steer'&&!message)return;if(action==='abort'&&!confirm('실행을 중지할까요?'))return;setBusy(true);setError('');try{if(s.relation?.kind==='subagent')await piApi('/api/subagents/'+encodeURIComponent(s.id),'POST',{action,...(action==='steer'?{message}:{})});else await piCommand(s.id,action==='steer'?{type:'steer',message}:{type:'abort'});if(action==='steer')setDraft(old=>({...old,[s.id]:''}));await load()}catch(e){setError((e as Error).message)}finally{setBusy(false)}}
 return <div className="rooms-app">
 {showList&&<Button variant="bare" className="room-list-scrim" aria-label="목록 닫기" onClick={()=>setShowList(false)}/>}
 <aside id="room-sidebar" className={'room-list '+(showList?'room-list-open':'room-list-closed')}>
 <ConversationSidebarHeader mode="rooms" sidebarId="room-sidebar" onClose={()=>setShowList(false)} onNew={()=>switchMode('chat')} onSwitchMode={switchMode}/>
 <div className="room-list-search"><TextInput aria-label="협업 세션 검색" placeholder="협업 세션 검색" value={query} onChange={e=>setQuery(e.target.value)}/></div>
 <div className="room-list-items">{roots.filter(s=>(label(s)+' '+s.cwd).toLowerCase().includes(query.toLowerCase())).map(s=><Button variant="bare" className={'room-list-item '+(root?.id===s.id?'is-selected':'')} key={s.id} onClick={()=>{setSelected(s.id);if(window.innerWidth<768)setShowList(false)}}><span className="room-list-icon"><Hash size={18}/></span><span className="room-list-copy"><strong>{label(s)}</strong><small>{s.cwd}</small></span></Button>)}</div>
 <div className="room-list-footer"><Button variant="ghost" onClick={openSettings}>설정</Button></div></aside>
 {!showList&&<ConversationRail mode="rooms" sidebarId="room-sidebar" onExpand={()=>setShowList(true)} onNew={()=>switchMode('chat')} onSwitchMode={switchMode} onSettings={openSettings}/>}
 <main className="flex min-w-0 flex-1 flex-col overflow-auto"><header className="conversation-topbar"><Button variant="ghost" size="icon" aria-label="목록 전환" onClick={()=>setShowList(v=>!v)}><Menu size={18}/></Button><strong>에이전트 협업</strong></header>
 <div className="mx-auto w-full max-w-[860px] space-y-4 p-5"><Notice message={error}/>{!root?<div className="room-welcome"><UsersRound size={40}/><h1>Pi 협업 세션</h1><p>메인 에이전트에게 하위 에이전트 협업을 요청하면 실제 실행 세션이 이곳에 표시됩니다.</p><Button onClick={()=>switchMode('chat')}>대화로 이동</Button></div>:<>
 <Panel className="p-4"><h2 className="font-semibold">{label(root)}</h2><p className="text-xs text-muted break-all">{root.cwd}</p><div className="mt-3 flex gap-2"><Button onClick={()=>openSession(root.id)}>메인 대화 열기</Button><Button disabled={busy||root.transient} onClick={()=>void side()}><Plus size={16}/> 사이드 대화</Button></div></Panel>
 {family.map(s=><Panel key={s.id} className="p-4 space-y-3"><div className="flex flex-wrap gap-2 justify-between"><strong>{s.id===root.id?'메인':s.relation?.kind==='subagent'?s.relation.profile:'사이드 대화'} · {label(s)}</strong><span className="text-xs text-muted">{s.relation?.kind==='subagent'?s.relation.status:running(s.id)?'실행 중':'대기'}</span></div>{s.relation?.kind==='subagent'&&<p className="text-sm">{s.relation.description}</p>}<Button onClick={()=>openSession(s.id)}>실제 세션 보기</Button>{running(s.id)&&<div className="space-y-2"><TextArea aria-label={label(s)+' 추가 지시'} value={draft[s.id]||''} onChange={e=>setDraft(old=>({...old,[s.id]:e.target.value}))}/><div className="flex gap-2"><Button disabled={busy||!draft[s.id]?.trim()} onClick={()=>void control(s,'steer')}>방향 수정</Button><Button variant="danger" disabled={busy} onClick={()=>void control(s,'abort')}>중지</Button></div></div>}</Panel>)}</>}</div></main></div>
}
