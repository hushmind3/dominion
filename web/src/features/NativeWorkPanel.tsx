import {NativeReview} from './NativeDesktopExtras'
import {useCallback,useEffect,useRef,useState} from 'react'
import {Button,SelectInput,TextInput} from '../components/Primitives'
import {piInvoke,onNative} from '../pi-desktop'
import {NativeComputerIndicator} from './NativeAdvancedSettings'

const err=(e:unknown)=>e instanceof Error?e.message:String(e)
export function NativeWorkPanel({id,active}:{id?:string;active:boolean}){
 const [show,setShow]=useState(false),[tab,setTab]=useState('files'),[error,setError]=useState(''),[busy,setBusy]=useState(false)
 const [dir,setDir]=useState(''),[entries,setEntries]=useState<any[]>([]),[file,setFile]=useState<any>(null),[diff,setDiff]=useState<any>(null),[cards,setCards]=useState<any[]>([]),[views,setViews]=useState<any[]>([]),[selected,setSelected]=useState<any>(null),[browser,setBrowser]=useState<any>(null),[url,setUrl]=useState('')
 const surface=useRef<HTMLDivElement>(null)
 const remote=id?.startsWith('remote:')||false
 const act=async(fn:()=>Promise<unknown>)=>{setBusy(true);setError('');try{await fn()}catch(e){setError(err(e))}finally{setBusy(false)}}
 const loadFiles=async(path:string)=>{const r=await piInvoke('fsList',{sessionId:id,path});setDir(path);setEntries(r.entries||[]);setFile(null)}
 const loadCards=useCallback(async()=>{if(!id||remote)return;try{setCards(await piInvoke('pluginContextCardsRead',id))}catch(e){setError(err(e))}},[id,remote])
 useEffect(()=>{if(!id||!show||!active)return;setError('');if(tab==='files')void act(()=>loadFiles(''));if(tab==='diff')void act(async()=>setDiff(await piInvoke('workspaceDiff',{sessionId:id})));if(tab==='plugins'&&!remote)void act(async()=>setViews(await piInvoke('pluginViews')));if(tab==='cards')void loadCards();if(tab==='browser'&&!remote)void act(async()=>{const b=await piInvoke('browserGetState');setBrowser(b);setUrl(b?.url||'')})},[id,tab,show,active,remote,loadCards])
 useEffect(()=>onNative('browserState',b=>{setBrowser(b);setUrl(b?.url||'')}),[])
 useEffect(()=>{if(!show||!active||tab!=='cards')return;return onNative('pluginContextCardsChanged',()=>void loadCards())},[show,active,tab,loadCards])
 useEffect(()=>{
  if(!show||!active||!id||remote||!['browser','plugins'].includes(tab)||tab==='plugins'&&!selected)return
  let disposed=false;let chain=Promise.resolve();const plug=tab==='plugins';const payload=selected?{pluginId:selected.pluginId,viewId:selected.viewId,sessionId:id}:null
  const toggle=(visible:boolean)=>plug?piInvoke('pluginViewSetVisible',{...payload,visible}):piInvoke('browserSetVisible',{visible})
  const bounds=()=>{const r=surface.current?.getBoundingClientRect();if(!r)return null;return {x:Math.round(r.x),y:Math.round(r.y),width:Math.max(0,Math.round(r.width)),height:Math.max(0,Math.round(r.height))}}
  const layout=()=>{const b=bounds();if(!b)return;chain=chain.then(async()=>{if(disposed)return;await piInvoke(plug?'pluginViewSetBounds':'browserSetBounds',b);await toggle(!document.hidden&&b.width>0&&b.height>0)}).catch(e=>{if(!disposed)setError(err(e))})}
  chain=chain.then(async()=>{if(plug)await piInvoke('pluginViewOpen',payload);if(!disposed)layout()}).catch(e=>{if(!disposed)setError(err(e))})
  const observer=new ResizeObserver(layout);if(surface.current)observer.observe(surface.current)
  window.addEventListener('resize',layout);document.addEventListener('scroll',layout,true);document.addEventListener('visibilitychange',layout)
  return()=>{disposed=true;observer.disconnect();window.removeEventListener('resize',layout);document.removeEventListener('scroll',layout,true);document.removeEventListener('visibilitychange',layout);void chain.then(()=>toggle(false)).catch(()=>{})}
 },[show,active,id,remote,tab,selected])
 if(!id)return null
 return <div className="px-2 py-1 space-y-2 text-xs">
 <NativeComputerIndicator sessionId={id}/>
 <Button size="sm" variant="ghost" onClick={()=>setShow(!show)}>{show?'작업 패널 접기':'작업 패널 · 파일 / 변경 / 브라우저'}</Button>
 {show&&active&&<div className="border rounded-xl border-divider bg-surface p-2 space-y-2">
 <div className="flex flex-wrap gap-1">{[['files','파일'],['diff','변경 사항'],...(!remote?[['review','변경 이력·복구'],['browser','브라우저'],['cards','컨텍스트 카드'],['plugins','플러그인 화면']]:[])].map(([k,l])=><Button key={k} size="sm" variant={tab===k?'primary':'ghost'} onClick={()=>{setSelected(null);setTab(k)}}>{l}</Button>)}</div>
 {error&&<p role="alert" className="text-rose-700">{error}</p>}
 {tab==='files'&&<div className="max-h-72 overflow-auto space-y-1"><div className="flex gap-1"><Button size="sm" disabled={!dir||busy} onClick={()=>void act(()=>loadFiles(dir.split('/').slice(0,-1).join('/')))}>상위</Button><Button size="sm" onClick={()=>void act(()=>loadFiles(dir))}>갱신</Button><span className="truncate">{dir||'작업 폴더'}</span></div>{entries.map(e=><Button key={e.name} size="sm" variant="ghost" className="w-full justify-start" onClick={()=>{const path=[dir,e.name].filter(Boolean).join('/');void act(async()=>{if(e.kind==='dir')await loadFiles(path);else setFile({name:path,...await piInvoke('fsRead',{sessionId:id,path})})})}}>{e.kind==='dir'?'📁':'📄'} {e.name}</Button>)}{file&&<div className="border-t border-divider pt-2"><strong>{file.name}</strong>{file.kind==='text'?<pre className="max-h-60 overflow-auto whitespace-pre-wrap break-all">{file.content}</pre>:file.kind==='image'&&file.dataUrl?<img className="max-h-52" src={file.dataUrl} alt={file.name}/>:<p>바이너리 또는 표시 크기 제한</p>}</div>}</div>}
 {tab==='diff'&&<><Button size="sm" onClick={()=>void act(async()=>setDiff(await piInvoke('workspaceDiff',{sessionId:id})))}>변경 새로고침</Button><pre className="max-h-60 overflow-auto whitespace-pre-wrap break-words">{diff?JSON.stringify(diff,null,2):'변경 조회 중'}</pre></>}
 {tab==='review'&&!remote&&<NativeReview id={id}/>}
 {tab==='cards'&&<div className="max-h-60 overflow-auto space-y-2"><Button size="sm" onClick={()=>void loadCards()}>갱신</Button>{cards.map(c=><div key={c.pluginId+'/'+c.id} className="border rounded-lg border-divider p-2"><strong>{c.title}</strong>{c.items?.map((row:any)=><div key={row.id} className="flex gap-2 items-center py-1"><div className="flex-1"><p>{row.title} {row.status||''}</p>{row.detail&&<p className="text-muted">{row.detail}</p>}{row.value&&<p>{row.value}</p>}</div>{row.onSelect&&<Button size="sm" disabled={busy} onClick={()=>void act(async()=>{await piInvoke('pluginContextCardAction',{sessionId:id,pluginId:c.pluginId,id:c.id,generation:c.generation,itemId:row.id});await loadCards()})}>열기</Button>}</div>)}{c.onAction&&<Button size="sm" onClick={()=>void act(()=>piInvoke('pluginContextCardAction',{sessionId:id,pluginId:c.pluginId,id:c.id,generation:c.generation}))}>전체 보기</Button>}</div>)}</div>}
 {tab==='browser'&&!remote&&<><div className="flex gap-1"><TextInput value={url} onChange={e=>setUrl(e.target.value)} placeholder="https://"/><Button size="sm" disabled={busy||!url.trim()} onClick={()=>void act(async()=>{const u=new URL(url);if(!['https:','http:'].includes(u.protocol))throw Error('HTTP(S) 주소만 입력하세요.');setBrowser(await piInvoke('browserNavigate',{sessionId:id,url:u.href}))})}>이동</Button>{(['back','forward','reload','stop'] as const).map(action=><Button key={action} size="sm" disabled={busy||!browser||(action==='back'&&!browser.canGoBack)||(action==='forward'&&!browser.canGoForward)||(action==='stop'&&!browser.isLoading)} onClick={()=>void act(()=>piInvoke('browserAction',{action}))}>{({back:'뒤로',forward:'앞으로',reload:'새로고침',stop:'정지'})[action]}</Button>)}<Button size="sm" disabled={!browser?.url} onClick={()=>void act(()=>piInvoke('browserOpenExternal',{url:browser.url}))}>외부 열기</Button></div><div ref={surface} className="h-[300px] rounded-lg bg-surface-soft border border-divider"/></>}
 {tab==='plugins'&&!remote&&<><SelectInput value={selected?.ref||''} onChange={e=>setSelected(views.find(v=>v.ref===e.target.value)||null)}><option value="">플러그인 뷰 선택</option>{views.map(v=><option key={v.ref} value={v.ref}>{v.title} · {v.pluginName}</option>)}</SelectInput>{selected&&<div ref={surface} className="h-[300px] rounded-lg bg-surface-soft border border-divider"/>}</>}
 </div>}
 </div>
}
