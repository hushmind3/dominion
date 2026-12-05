import {useEffect,useState} from 'react'
import {Button} from './components/Primitives'
type Request={requestId:string;kind:'confirm'|'select'|'input'|'editor';title:string;message?:string;options?:string[];prefill?:string;placeholder?:string}
type State={requests:Request[];statuses:Record<string,string>;widgets:Record<string,string[]>}
export function PiNativeNotice({session}:{session?:string}){
 const [state,setState]=useState<State|null>(null),[answer,setAnswer]=useState(''),[error,setError]=useState(''),[pending,setPending]=useState(false)
 const [provider,setProvider]=useState(''),[key,setKey]=useState(''),[model,setModel]=useState(''),[baseUrl,setBaseUrl]=useState('http://127.0.0.1:11434/v1')
 const [notice,setNotice]=useState('')
 const q=state?.requests.find(r=>r.kind!=='confirm')
 useEffect(()=>{setAnswer(q?.prefill??'');setError('')},[q?.requestId])
 useEffect(()=>{setState(null);if(!session)return;let active=true;let busy=false;const controller=new AbortController()
  const load=async()=>{if(busy)return;busy=true;try{const r=await fetch('/api/sessions/'+encodeURIComponent(session)+'/ui',{signal:controller.signal});if(r.ok&&active)setState(await r.json())}catch{}finally{busy=false}}
  void load();const timer=setInterval(load,1200);return()=>{active=false;controller.abort();clearInterval(timer)}
 },[session])
 async function nativePost(path:string,body:unknown){
  const r=await fetch(path,{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(body)})
  const data=await r.json();if(!r.ok)throw Error(data.error||'Pi request failed');return data
 }
 async function reply(value:string|null){if(!q||!session||pending)return;setPending(true);try{
  await nativePost('/api/sessions/'+encodeURIComponent(session)+'/ui-answer',{requestId:q.requestId,answer:value})
  setState(old=>old?{...old,requests:old.requests.filter(r=>r.requestId!==q.requestId)}:old)
 }catch(e){setError((e as Error).message)}finally{setPending(false)}}
 async function connect(local:boolean){setNotice('');setPending(true);try{
  if(local)await nativePost('/api/models/local',{id:model.trim(),baseUrl:baseUrl.trim(),contextWindow:32768,maxTokens:4096})
  else {await nativePost('/api/models/runtime-key',{provider:provider.trim(),key});setKey('')}
  setNotice('Pi 모델 설정 적용. 목록을 새로고침합니다.');window.dispatchEvent(new Event('dominion-refresh'))
 }catch(e){setNotice((e as Error).message)}finally{setPending(false)}}
 return <>
 <details className="fixed bottom-2 right-2 z-40 max-w-[min(360px,95vw)] rounded-xl border border-divider bg-surface p-2 text-xs shadow">
  <summary className="cursor-pointer font-semibold">Pi · 공통 GUI 이식 미리보기</summary>
  <p className="my-2">실행 권한은 Pi 서버 설정을 따릅니다. 미연결 기능은 오류로 표시되며 기존 Pi 화면은 별도 실행 가능합니다.</p>
  <p className="my-1 font-semibold">Pi 모델 인증</p>
  <input className="w-full border rounded p-1" placeholder="Provider ID" value={provider} onChange={e=>setProvider(e.target.value)}/>
  <input className="w-full border rounded p-1" placeholder="API key" type="password" autoComplete="off" value={key} onChange={e=>setKey(e.target.value)}/>
  <Button type="button" disabled={pending||!provider.trim()||!key} onClick={()=>void connect(false)}>키 연결</Button>
  <p className="my-1 font-semibold">로컬 모델</p>
  <input className="w-full border rounded p-1" placeholder="모델 ID" value={model} onChange={e=>setModel(e.target.value)}/>
  <input className="w-full border rounded p-1" placeholder="로컬 API URL" value={baseUrl} onChange={e=>setBaseUrl(e.target.value)}/>
  <Button type="button" disabled={pending||!model.trim()} onClick={()=>void connect(true)}>Pi에 등록</Button>
  {notice&&<p role="status">{notice}</p>}
  {state&&Object.entries(state.statuses).map(([k,v])=><p key={k}>{k}: {v}</p>)}
  {state&&Object.entries(state.widgets).map(([k,v])=><pre key={k} className="whitespace-pre-wrap">{v.join('\n')}</pre>)}
 </details>
 {q&&<div className="fixed inset-0 z-[100] grid place-items-center bg-black/40 p-4"><div role="dialog" aria-modal="true" className="w-full max-w-lg rounded-xl bg-surface p-4">
  <h2 className="font-bold">{q.title}</h2><p>{q.message}</p>
  {q.kind==='select'?q.options?.map(o=><Button key={o} type="button" disabled={pending} onClick={()=>void reply(o)}>{o}</Button>):<textarea className="w-full border p-2" value={answer} placeholder={q.placeholder} onChange={e=>setAnswer(e.target.value)}/>}
  {error&&<p role="alert">{error}</p>}
  <Button type="button" disabled={pending} onClick={()=>void reply(null)}>취소</Button>
  {q.kind!=='select'&&<Button type="button" disabled={pending} onClick={()=>void reply(answer)}>전달</Button>}
 </div></div>}
 </>
}
