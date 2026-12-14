import {useState} from 'react'
import {ShieldCheck,ShieldAlert} from 'lucide-react'
import {post,type Approval} from '../api'
import {Button} from './Primitives'
import {useRemote} from './UI'
import {formatRunEventDetail} from '../runEventPresentation'
import {formatDateTime,t,useLocale} from '../i18n'

type Outstanding=Approval&{runId?:string;requestedAt?:string;orphaned?:boolean}
type Decision={resolved:boolean;resumed?:boolean;error?:string}

/** Approval queue as effect cards (blueprint §3.2): each card states the
 * effect, the exact target and whether it can be undone. Routine local
 * changes may be approved as a batch; deletion, external sending, payment
 * and publishing are always decided one by one. Server status is
 * authoritative; no local optimistic "approved" state. */
export function PendingApprovalsPanel(){
 const locale=useLocale()
 const pending=useRemote<Outstanding[]>('/api/approvals',[])
 const [busyId,setBusyId]=useState('')
 const [error,setError]=useState('')
 const [notice,setNotice]=useState('')
 const decide=async(id:string,allow:boolean)=>{
  if(busyId)return
  setBusyId(id);setError('');setNotice('')
  try{
   const response=await post<Decision>('/api/approvals',{id,allow})
   if(!response.resolved)throw Error(response.error||t('ops.approvals.alreadyHandled'))
   setNotice(response.resumed
    ? t('ops.approvals.delivered')
    : t('ops.approvals.savedOnly'))
  }catch(err){setError((err as Error).message)}
  finally{
   await pending.reload()
   setBusyId('')
  }
 }
 const batchable=pending.value.filter(item=>item.card?.batchable)
 const decideBatch=async()=>{
  if(busyId||!batchable.length)return
  setBusyId('batch');setError('');setNotice('')
  let done=0
  try{
   for(const item of batchable){
    const response=await post<Decision>('/api/approvals',{id:item.id,allow:true})
    if(response.resolved)done+=1
   }
   setNotice(locale==='en'?`Approved ${done} routine requests.`:`일반 요청 ${done}건을 승인했습니다.`)
  }catch(err){setError((err as Error).message)}
  finally{
   await pending.reload()
   setBusyId('')
  }
 }
 if(!pending.loading&&!pending.error&&!pending.value.length&&!error&&!notice)return null
 return <section aria-label={t('ops.approvals.title')}
  className="mb-5 rounded-xl border border-divider bg-white p-4">
  <div className="mb-3 flex flex-wrap items-center gap-2">
   <ShieldCheck size={18} className="text-muted"/>
   <h2 className="text-ui-sm font-bold">{t('ops.approvals.title')}</h2>
   <span className="text-ui-xs text-muted">{pending.value.length}</span>
   {batchable.length>1&&<Button variant="primary" size="sm" type="button"
    onClick={()=>void decideBatch()} disabled={!!busyId}>
    {locale==='en'?`Approve ${batchable.length} routine`:`일반 ${batchable.length}건 묶음 승인`}
   </Button>}
   <Button variant="ghost" size="sm" type="button"
    onClick={()=>void pending.reload()} disabled={!!busyId}>{t('ops.refresh')}</Button>
  </div>
  {pending.loading&&!pending.value.length&&<p role="status" className="text-ui-xs text-muted">{t('common.processing')}</p>}
  {pending.error&&<p role="alert" className="mb-2 text-ui-xs text-status-danger">{pending.error}</p>}
  {error&&<p role="alert" className="mb-2 text-ui-xs text-status-danger">{error}</p>}
  {notice&&<p role="status" className="mb-2 text-ui-xs text-muted">{notice}</p>}
  <div className="space-y-2">
   {pending.value.slice(0,20).map(item=><article key={item.id}
    className="rounded-lg border border-divider-soft bg-surface-soft p-3">
    <div className="flex flex-wrap items-center justify-between gap-2">
     <div className="min-w-0 flex-1">
      <strong className="block text-ui-xs">{item.card?.effect||item.tool||t('ops.tool')}</strong>
      <p className="mt-1 break-all text-ui-tiny text-muted">
       {item.card?.target||item.tool}
       {item.card?` · ${item.card.reversible?(locale==='en'?'reversible':'되돌릴 수 있음'):(locale==='en'?'not reversible':'되돌리기 어려움')}`:''}
       {item.card?.individualOnly?` · ${locale==='en'?'individual decision':'개별 확인'}`:''}
      </p>
      <p className="mt-1 text-ui-tiny text-muted">
       {item.status==='interrupted'?t('ops.approvals.interrupted'):t('ops.approvals.pending')}
       {item.requestedAt?' · '+formatDateTime(item.requestedAt):''}
      </p>
     </div>
     <div className="flex items-center gap-2">
      <Button variant="secondary" size="sm" type="button" disabled={!!busyId}
       onClick={()=>void decide(item.id,false)}>{t('chat.deny')}</Button>
      <Button variant="primary" size="sm" type="button" disabled={!!busyId}
       onClick={()=>void decide(item.id,true)}>{t('chat.approve')}</Button>
     </div>
    </div>
    <details className="mt-2 text-ui-tiny">
     <summary className="cursor-pointer text-muted">{t('ops.approvals.inspect')}</summary>
     <pre className="mt-2 max-h-40 overflow-auto whitespace-pre-wrap break-words rounded bg-white p-2">
      {formatRunEventDetail({arguments:item.args,runId:item.runId,sessionId:item.sessionId})}
     </pre>
    </details>
   </article>)}
   {pending.value.length>20&&<p className="inline-flex items-center gap-2 text-ui-tiny text-muted">
    <ShieldAlert size={13}/>{t('ops.approvals.more',{count:pending.value.length-20})}
   </p>}
  </div>
 </section>
}
