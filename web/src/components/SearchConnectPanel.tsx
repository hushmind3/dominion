import {useState} from 'react'
import {Search} from 'lucide-react'
import {post} from '../api'
import {Button} from './Primitives'
import {useRemote} from './UI'

// 빠른 검색 연결. 연결 안 해도 무료 검색으로 바로 된다. 연결하면
// 더 빠른 검색을 같이 쓴다. 키는 한 번만 넣고, 다시 보여주지 않으며,
// 모델에게도 보이지 않는다. 설정 숫자는 없다. 연결/해제만 있다.

type SearchProvider={id:string;label:string;connected:boolean}

export function SearchConnectPanel(){
 const remote=useRemote<{providers:SearchProvider[];message:string}>(
  '/api/search-connect',{providers:[],message:''})
 const [drafts,setDrafts]=useState<Record<string,string>>({})
 const [busy,setBusy]=useState('')
 const [error,setError]=useState('')
 const providers=remote.value.providers||[]

 const act=async(provider:SearchProvider,connect:boolean)=>{
  if(busy)return
  setBusy(provider.id);setError('')
  try{
   await post(connect?'/api/search-connect':'/api/search-connect/disconnect',
    connect?{provider:provider.id,key:drafts[provider.id]||''}:{provider:provider.id})
   setDrafts(d=>({...d,[provider.id]:''}))
   void remote.reload()
  }catch(err){
   setError((err as Error).message)
  }finally{setBusy('')}
 }

 return <section className="mt-4 rounded-xl border border-divider bg-white px-4 py-3">
  <div className="mb-1 flex flex-wrap items-center gap-2">
   <Search size={16} className="text-muted"/>
   <h2 className="text-ui-sm font-bold">빠른 검색 연결</h2>
  </div>
  <p className="mb-2 text-ui-xs text-muted">
   {remote.value.message||'연결 안 해도 무료 검색으로 바로 돼요.'}
  </p>
  {error&&<p className="mb-2 text-ui-xs text-status-danger">{error}</p>}
  <ul className="divide-y divide-divider">
   {providers.map(provider=><li key={provider.id}
    className="flex flex-wrap items-center gap-2 py-2 text-ui-xs">
    <strong className="text-ink">{provider.label}</strong>
    <span className={`rounded px-1.5 py-0.5 text-ui-micro font-bold ${
     provider.connected?'bg-status-success-surface text-status-success':'bg-status-warning-surface text-status-warning-ink'}`}>
     {provider.connected?'연결됨':'연결 안 됨'}
    </span>
    <span className="ml-auto flex items-center gap-1.5">
     {!provider.connected&&<input type="password" autoComplete="off"
      aria-label={`${provider.label} 연결 키`}
      placeholder="연결 키 붙여넣기"
      value={drafts[provider.id]||''}
      onChange={e=>setDrafts(d=>({...d,[provider.id]:e.target.value}))}
      className="w-44 rounded-lg border border-divider px-2 py-1 text-ui-xs"/>}
     <Button variant="ghost" size="sm" type="button" disabled={!!busy}
      onClick={()=>void act(provider,!provider.connected)}>
      {provider.connected?'연결 해제':'연결하기'}
     </Button>
    </span>
   </li>)}
  </ul>
 </section>
}
