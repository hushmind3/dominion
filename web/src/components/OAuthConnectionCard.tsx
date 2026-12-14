import type {ReactNode} from 'react'

type Props={
 title:string
 status:string
 statusTone:'connected'|'available'|'disconnected'
 accountId?:string
 model?:string
 hint?:string
 children:ReactNode
}

/** Shared card for OAuth, CLI and API-key connections: content never competes with action buttons for width. */
export function OAuthConnectionCard({title,status,statusTone,accountId,model,hint,children}:Props){
 return <article className="flex min-w-0 flex-col rounded-xl border border-divider-soft bg-surface-soft p-4">
  <div className="min-w-0">
   <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1.5">
    <h3 className="m-0 min-w-0 break-words text-ui-sm font-bold leading-5 text-ink-soft">{title}</h3>
    <span role="status" className={'inline-flex shrink-0 items-center rounded-md px-2 py-1 text-ui-micro font-semibold '+(statusTone==='connected'?'bg-status-success-surface text-status-success':statusTone==='available'?'bg-status-warning-surface text-status-warning-ink':'bg-divider-quiet text-muted')}>{status}</span>
   </div>
   {accountId&&<p className="mt-2 break-all rounded-lg bg-white px-2.5 py-2 text-ui-micro text-muted">계정 · {accountId}</p>}
   {model&&<p className="mt-2 break-words text-ui-tiny text-muted">기본 모델 · {model}</p>}
   {hint&&<p className="mt-2 text-ui-tiny leading-5 text-muted">{hint}</p>}
  </div>
  <div className="mt-3 flex flex-wrap items-center gap-2 border-t border-divider pt-3">{children}</div>
 </article>
}
