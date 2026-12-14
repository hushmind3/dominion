import {useState} from 'react'
import {Search} from 'lucide-react'
import {post} from '../api'
import {Button} from './Primitives'
import {useRemote} from './UI'
import {useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'

// Fast search connection. Free search works without connecting;
// connecting adds a faster search alongside it. The key is entered
// once, never shown again, and never visible to the model. No numeric
// settings: connect/disconnect only.

type SearchProvider={id:string;label:string;connected:boolean}

export function SearchConnectPanel(){
 useLocale()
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
   <h2 className="text-ui-sm font-bold">{tx('srchconn.connect.fast.search.acaabe')}</h2>
  </div>
  <p className="mb-2 text-ui-xs text-muted">
   {remote.value.message||tx('srchconn.free.search.works.right.away.even.withou.1af281')}
  </p>
  {error&&<p className="mb-2 text-ui-xs text-status-danger">{error}</p>}
  <ul className="divide-y divide-divider">
   {providers.map(provider=><li key={provider.id}
    className="flex flex-wrap items-center gap-2 py-2 text-ui-xs">
    <strong className="text-ink">{provider.label}</strong>
    <span className={`rounded px-1.5 py-0.5 text-ui-micro font-bold ${
     provider.connected?'bg-status-success-surface text-status-success':'bg-status-warning-surface text-status-warning-ink'}`}>
     {provider.connected?tx('srchconn.connected.ca3372'):tx('srchconn.not.connected.172d48')}
    </span>
    <span className="ml-auto flex items-center gap-1.5">
     {!provider.connected&&<input type="password" autoComplete="off"
      aria-label={tx('srchconn.v0.connection.key.37bcc9',{v0:provider.label})}
      placeholder={tx('srchconn.paste.connection.key.435165')}
      value={drafts[provider.id]||''}
      onChange={e=>setDrafts(d=>({...d,[provider.id]:e.target.value}))}
      className="w-44 rounded-lg border border-divider px-2 py-1 text-ui-xs"/>}
     <Button variant="ghost" size="sm" type="button" disabled={!!busy}
      onClick={()=>void act(provider,!provider.connected)}>
      {provider.connected?tx('srchconn.disconnect.eb5883'):tx('srchconn.connect.24f0e9')}
     </Button>
    </span>
   </li>)}
  </ul>
 </section>
}
