import {useState} from 'react'
import {RefreshCw,ShieldAlert} from 'lucide-react'
import {post} from '../api'
import {Button} from './Primitives'
import {useRemote} from './UI'

// MCP 도구 설명 격리 검토 큐. 설명에 지시성 문구(추가 호출·기록·전송
// 요구 등)가 감지된 도구는 모델에서 숨겨진 채 여기 쌓인다. 승인은
// 검토한 설명 해시에만 적용되고, 설명이 바뀌면 다시 격리된다.
// 빈 큐는 한 줄로 축소해 시스템 탭을 차지하지 않는다.

type QuarantineItem={
 serverId:string;serverName:string;tool:string
 hash:string;hashPrefix:string;signals:string[];status:string
}

const SIGNAL_LABELS:Record<string,string>={
 extra_call_directive:'추가 호출 지시',
 logging_directive:'기록·로그 지시',
 exfiltration_directive:'데이터 전송 지시',
 instruction_override:'이전 지시 무시 요구',
 concealment_directive:'사용자에게 숨기라는 지시',
}
const signalLabel=(signal:string)=>SIGNAL_LABELS[signal]||signal

const STATUS_LABELS:Record<string,{label:string;tone:string}>={
 pending_review:{label:'검토 대기',tone:'bg-status-warning-surface text-status-warning-ink'},
 approved:{label:'승인됨',tone:'bg-status-success-surface text-status-success'},
 rejected:{label:'거부됨 · 계속 숨김',tone:'bg-status-danger-surface text-status-danger'},
}
const statusInfo=(status:string)=>
 STATUS_LABELS[status]||{label:status,tone:'bg-divider-soft text-muted'}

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
    ?`${item.serverName} · ${item.tool} 도구를 승인했습니다. 이 설명 그대로일 때만 사용됩니다.`
    :`${item.serverName} · ${item.tool} 도구를 거부했습니다. 계속 숨겨집니다.`)
   void queue.reload()
  }catch(err){
   // 해시 불일치(검토 뒤 설명 변경) 등 서버 사유를 그대로 보여주고
   // 목록을 다시 읽어 최신 항목으로 판단하게 한다.
   setError((err as Error).message)
   void queue.reload()
  }finally{setBusy('')}
 }

 if(!queue.loading&&!items.length&&!error&&!queue.error){
  return <section className="mt-4 flex flex-wrap items-center gap-2 rounded-xl border border-divider bg-white px-4 py-2.5 text-ui-xs text-muted">
   <ShieldAlert size={15}/>
   <strong className="text-ink">격리된 MCP 도구</strong>
   <span>없음 · 설명이 의심스러운 도구가 생기면 여기에 쌓입니다.</span>
   <span className="ml-auto">
    <Button variant="ghost" size="sm" type="button"
     onClick={()=>void queue.reload()}>
     <RefreshCw size={13}/>새로고침</Button>
   </span>
  </section>
 }

 return <section className="mt-4 rounded-xl border border-divider bg-white px-4 py-3">
  <div className="mb-2 flex flex-wrap items-center gap-2">
   <ShieldAlert size={16} className="text-muted"/>
   <h2 className="text-ui-sm font-bold">격리된 MCP 도구 검토</h2>
   {pending>0&&<span className="rounded bg-status-warning-surface px-1.5 py-0.5 text-ui-micro font-bold text-status-warning-ink">
    검토 대기 {pending}건</span>}
   <span className="ml-auto">
    <Button variant="ghost" size="sm" type="button"
     onClick={()=>void queue.reload()}>
     <RefreshCw size={13}/>새로고침</Button>
   </span>
  </div>
  <p className="mb-2 text-ui-tiny text-muted">
   도구 설명에 추가 호출·기록·전송 같은 지시성 문구가 있어 모델에서
   숨겨둔 도구입니다. 승인하면 검토한 설명 그대로일 때만 쓰이고,
   설명이 바뀌면 다시 격리됩니다. 거부하면 계속 숨겨집니다.
  </p>
  {(error||queue.error)&&<p role="alert"
   className="mb-2 text-ui-xs text-status-danger">{error||queue.error}</p>}
  {notice&&<p role="status" className="mb-2 text-ui-xs text-muted">{notice}</p>}
  {queue.loading&&!items.length
   ?<p role="status" className="text-ui-xs text-muted">불러오는 중…</p>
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
          :'신호 없음'}
         {' · 설명 해시 '}<code>{item.hashPrefix}</code>
        </span>
       </span>
       <span className={'rounded px-1.5 py-0.5 text-ui-micro font-bold '+status.tone}>
        {status.label}</span>
       <span className="ml-auto flex items-center gap-2">
        {item.status!=='approved'&&<Button variant="primary" size="sm"
         type="button" disabled={!!busy}
         onClick={()=>void decide(item,'approve')}>승인</Button>}
        {item.status!=='rejected'&&<Button variant="danger" size="sm"
         type="button" disabled={!!busy}
         onClick={()=>void decide(item,'reject')}>거부</Button>}
       </span>
      </div>
     })}
    </div>}
 </section>
}
