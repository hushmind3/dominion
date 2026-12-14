import {useState} from 'react'
import {RefreshCw,ShieldAlert} from 'lucide-react'
import {post} from '../api'
import {Button} from './Primitives'
import {useRemote} from './UI'
import {tx} from '../i18n/uiExtra'

// Review queue for quarantined MCP tool descriptions. Tools whose
// descriptions contain directive wording (extra calls, logging, sending
// data, etc.) stay hidden from the model and collect here. Approval
// applies only to the reviewed description hash; a changed description
// is quarantined again. An empty queue collapses to one line.

type QuarantineItem={
 serverId:string;serverName:string;tool:string
 hash:string;hashPrefix:string;signals:string[];status:string
}

const signalLabel=(signal:string)=>({
 extra_call_directive:tx('quarantine.extra.call.directive.ea394a'),
 logging_directive:tx('quarantine.logging.directive.d2678f'),
 exfiltration_directive:tx('quarantine.data.sending.directive.98ce5b'),
 instruction_override:tx('quarantine.asks.to.ignore.previous.instructions.a52190'),
 concealment_directive:tx('quarantine.asks.to.hide.from.the.user.02fe77'),
 } as Record<string,string>)[signal]||signal

const statusInfo=(status:string)=>
 ({
  pending_review:{label:tx('quarantine.awaiting.review.29a806'),tone:'bg-status-warning-surface text-status-warning-ink'},
  approved:{label:tx('quarantine.approved.b44b3d'),tone:'bg-status-success-surface text-status-success'},
  rejected:{label:tx('quarantine.rejected.stays.hidden.33b7ab'),tone:'bg-status-danger-surface text-status-danger'},
 } as Record<string,{label:string;tone:string}>)[status]||{label:status,tone:'bg-divider-soft text-muted'}

export function QuarantinePanel(){
 const queue=useRemote<QuarantineItem[]>('/api/mcp/quarantine',[])
 const [busy,setBusy]=useState('')
 const [error,setError]=useState('')
 const [notice,setNotice]=useState('')
 const items=queue.value
 const pending=items.filter(item=>item.status==='pending_review').length

 const decide=async(item:QuarantineItem,decision:'approve'|'reject')=>{
  const key=item.serverId+'/'+item.tool
  if(busy)return
  setBusy(key);setError('');setNotice('')
  try{
   await post('/api/mcp/quarantine/decide',{
    serverId:item.serverId,tool:item.tool,hash:item.hash,decision})
   setNotice(decision==='approve'
    ?tx('quarantine.approved.the.v0.v1.tool.it.will.only.be.used.ddde5a',{v0:item.serverName,v1:item.tool})
    :tx('quarantine.rejected.the.v0.v1.tool.it.will.stay.hidden.3641d4',{v0:item.serverName,v1:item.tool}))
   void queue.reload()
  }catch(err){
   // Show the server reason as-is (e.g. hash mismatch after the
   // description changed) and reload so the latest items are judged.
   setError((err as Error).message)
   void queue.reload()
  }finally{setBusy('')}
 }

 if(!queue.loading&&!items.length&&!error&&!queue.error){
  return <section className="mt-4 flex flex-wrap items-center gap-2 rounded-xl border border-divider bg-white px-4 py-2.5 text-ui-xs text-muted">
   <ShieldAlert size={15}/>
   <strong className="text-ink">{tx('quarantine.quarantined.mcp.tools.562883')}</strong>
   <span>{tx('quarantine.none.tools.with.suspicious.descriptions.will.f70872')}</span>
   <span className="ml-auto">
    <Button variant="ghost" size="sm" type="button"
     onClick={()=>void queue.reload()}>
     <RefreshCw size={13}/>{tx('quarantine.refresh.deb94a')}</Button>
   </span>
  </section>
 }

 return <section className="mt-4 rounded-xl border border-divider bg-white px-4 py-3">
  <div className="mb-2 flex flex-wrap items-center gap-2">
   <ShieldAlert size={16} className="text-muted"/>
   <h2 className="text-ui-sm font-bold">{tx('quarantine.review.quarantined.mcp.tools.d31f8f')}</h2>
   {pending>0&&<span className="rounded bg-status-warning-surface px-1.5 py-0.5 text-ui-micro font-bold text-status-warning-ink">
    {tx('quarantine.v0.awaiting.review.5e8d99',{v0:pending})}</span>}
   <span className="ml-auto">
    <Button variant="ghost" size="sm" type="button"
     onClick={()=>void queue.reload()}>
     <RefreshCw size={13}/>{tx('quarantine.refresh.deb94a')}</Button>
   </span>
  </div>
  <p className="mb-2 text-ui-tiny text-muted">
   {tx('quarantine.these.tools.are.hidden.from.the.model.becaus.05d0c0')}
  </p>
  {(error||queue.error)&&<p role="alert"
   className="mb-2 text-ui-xs text-status-danger">{error||queue.error}</p>}
  {notice&&<p role="status" className="mb-2 text-ui-xs text-muted">{notice}</p>}
  {queue.loading&&!items.length
   ?<p role="status" className="text-ui-xs text-muted">{tx('quarantine.loading.c78656')}</p>
   :<div className="divide-y divide-divider-soft">
     {items.map(item=>{
      const key=item.serverId+'/'+item.tool
      const status=statusInfo(item.status)
      return <div key={key}
       className="flex flex-wrap items-center gap-x-3 gap-y-1.5 py-2 text-ui-xs">
       <span className="min-w-0">
        <strong className="break-all">{item.serverName} · {item.tool}</strong>
        <span className="block text-ui-tiny text-muted">
         {item.signals.length
          ?item.signals.map(signalLabel).join(' · ')
          :tx('quarantine.no.signals.3eddf2')}
         {tx('quarantine.description.hash.3d04eb')}<code>{item.hashPrefix}</code>
        </span>
       </span>
       <span className={'rounded px-1.5 py-0.5 text-ui-micro font-bold '+status.tone}>
        {status.label}</span>
       <span className="ml-auto flex items-center gap-2">
        {item.status!=='approved'&&<Button variant="primary" size="sm"
         type="button" disabled={!!busy}
         onClick={()=>void decide(item,'approve')}>{tx('quarantine.approve.0d1cd6')}</Button>}
        {item.status!=='rejected'&&<Button variant="danger" size="sm"
         type="button" disabled={!!busy}
         onClick={()=>void decide(item,'reject')}>{tx('quarantine.reject.36fa75')}</Button>}
       </span>
      </div>
     })}
    </div>}
 </section>
}
