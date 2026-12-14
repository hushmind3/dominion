import {useState} from 'react'
import {Check,RefreshCw,SlidersHorizontal} from 'lucide-react'
import {post} from '../api'
import {tx,type UiExtraKey} from '../i18n/uiExtra'
import {Panel,refresh,useRemote} from './UI'

type ExtensionKey='mcp'|'memory'|'skills'|'channels'|'strategies'
type RuntimePolicy={enabled:Partial<Record<ExtensionKey,boolean>>;configured:Partial<Record<ExtensionKey,boolean>>;runtime?:string}
const features:{key:ExtensionKey;label:UiExtraKey;desc:UiExtraKey}[]=[
 {key:'mcp',label:'extruntime.connected.tools.c194f6',desc:'extruntime.connected.external.mcp.servers.and.tools.f9c5ce'},
 {key:'memory',label:'extruntime.long.term.memory.bced6a',desc:'extruntime.recall.and.learning.chat.history.remains.99a32c'},
 {key:'skills',label:'extruntime.skills.2b4712',desc:'extruntime.optional.skill.search.and.instructions.93c4f8'},
 {key:'channels',label:'extruntime.message.channels.5cd440',desc:'extruntime.external.channels.such.as.discord.and.bc4b65'},
 {key:'strategies',label:'extruntime.strategies.adaptation.2300fc',desc:'extruntime.optional.strategies.learning.and.adaptation.0a9585'},
]
/** Existing settings screen, not another tab or navigation route. Policy is
 * a replaceable object: preserve unrelated keys on each update. */
export function ExtensionRuntimeControls(){
 const remote=useRemote<RuntimePolicy>('/api/extensions/runtime',{enabled:{},configured:{}})
 const [saving,setSaving]=useState<ExtensionKey|'reset'|null>(null)
 const [error,setError]=useState('')
 const [saved,setSaved]=useState(false)
 const save=async(next:Partial<Record<ExtensionKey,boolean>>,key:ExtensionKey|'reset')=>{
  if(saving||remote.loading)return
  setSaving(key);setError('');setSaved(false)
  try{
   const result=await post<RuntimePolicy>('/api/extensions/runtime',next)
   remote.setValue({enabled:result.enabled||{},configured:result.configured||{}})
   setSaved(true)
   refresh('/api/extensions/runtime','/api/tools')
  }catch(err){setError((err as Error).message)}
  finally{setSaving(null)}
 }
 return <Panel className="min-w-0 p-5">
  <div className="flex flex-wrap items-center justify-between gap-3">
   <div className="flex items-center gap-2"><SlidersHorizontal size={18} className="text-brand-warm"/>
    <h3 className="m-0 text-sm font-bold">{tx('extruntime.feature.switches.e71ee8')}</h3>
   </div>
   <button type="button" disabled={Boolean(saving)||remote.loading}
    onClick={()=>void save({},'reset')}
    className="inline-flex items-center gap-1.5 rounded-lg border border-divider px-2.5 py-1.5 text-ui-tiny text-ink-muted hover:bg-surface-soft disabled:opacity-50">
    <RefreshCw size={13}/>{tx('extruntime.restore.defaults.a2d19e')}
   </button>
  </div>
  <p className="mt-2 text-ui-tiny leading-5 text-muted">{tx('extruntime.enable.or.disable.optional.product.capabilities.84a69d')}</p>
  {remote.loading&&<p role="status" className="mt-3 text-ui-tiny text-muted">{tx('extruntime.loading.settings.e0bc6e')}</p>}
  {remote.error&&<p role="alert" className="mt-2 text-xs text-status-danger">{remote.error}</p>}
  <div className="mt-3 grid gap-2">
   {features.map(feature=><label key={feature.key} className="flex cursor-pointer items-center justify-between gap-3 rounded-xl border border-divider-soft bg-white px-3 py-2.5">
    <span className="min-w-0"><strong className="block text-ui-xs text-ink-soft">{tx(feature.label)}</strong>
     <small className="block text-ui-micro leading-4 text-muted">{tx(feature.desc)}</small>
    </span>
    <input type="checkbox" role="switch" checked={remote.value.enabled[feature.key]!==false}
     disabled={remote.loading||Boolean(saving)||Boolean(remote.error)}
     aria-label={tx(feature.label)}
     onChange={event=>void save({...remote.value.configured,[feature.key]:event.target.checked},feature.key)}
     className="size-4 shrink-0 accent-brand-warm"/>
   </label>)}
  </div>
  {saved&&<p role="status" className="mt-3 flex items-center gap-1 text-ui-tiny text-status-success"><Check size={13}/>{tx('extruntime.feature.policy.saved.2b24d7')}</p>}
  {error&&<p role="alert" className="mt-3 break-words text-ui-tiny text-status-danger">{error}</p>}
 </Panel>
}
