import {Smartphone,RefreshCw} from 'lucide-react'
import {useRemote,SectionCard,ErrorText} from './UI'
import {Button} from './Primitives'
import {useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'

type SparePhoneStatus={connected:boolean;state:string;reason?:string;error?:string}

// Spare-phone hand: shows the real connection state only. When no
// phone is configured the panel says so; it never pretends a phone
// is attached. Setup stays conversational (the orchestrator walks
// the owner through installing the phone-side server app).
export function SparePhonePanel(){
 useLocale()
 const remote=useRemote<SparePhoneStatus>('/api/spare-phone/status',{connected:false,state:'not_connected'})
 const state=remote.value.state
 const label=state==='connected'?tx('sparephone.connected'):state==='unreachable'?tx('sparephone.unreachable'):tx('sparephone.notConnected')
 return <SectionCard>
  <div className="mb-1 flex flex-wrap items-center gap-2">
   <Smartphone size={16} className="text-muted"/>
   <h2 className="text-ui-sm font-bold">{tx('sparephone.title')}</h2>
   <span className={`rounded px-1.5 py-0.5 text-ui-micro font-bold ${remote.value.connected?'bg-status-success-surface text-status-success':'bg-status-warning-surface text-status-warning-ink'}`}>{label}</span>
   <span className="ml-auto"><Button variant="ghost" size="sm" type="button" onClick={()=>void remote.reload()}><RefreshCw size={13}/> {tx('sparephone.refresh')}</Button></span>
  </div>
  <p className="text-ui-xs text-muted">{tx('sparephone.desc')}</p>
  {(remote.value.reason||remote.value.error)&&<p className="mt-2 break-words text-ui-tiny text-muted">{remote.value.reason||remote.value.error}</p>}
  <ErrorText>{remote.error}</ErrorText>
 </SectionCard>
}
