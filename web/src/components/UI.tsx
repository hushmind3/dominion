import {t} from '../i18n'
import React,{useCallback,useEffect,useRef,useState} from 'react'
import {Check,Plus} from 'lucide-react'
import {get} from '../api'
import {matchesRefreshTarget,type RefreshScope} from '../refreshEvents'
import {Button} from './Primitives'
export function Panel({children,className='',...rest}:{children:React.ReactNode;className?:string;[key:string]:any}){return <section className={['min-w-0 rounded-2xl border border-divider bg-surface shadow-panel',className].join(' ')} {...rest}>{children}</section>}
/** Page title is exactly one line: title left, actions right. No eyebrow
 * or description lines stacked above the content (UX audit S2-9). */
export function Headline({title,actions}:{title:string;actions?:React.ReactNode}){return <header className="mb-4 flex min-h-10 flex-nowrap items-center justify-between gap-3 overflow-x-auto whitespace-nowrap"><h1 className="m-0 shrink-0 text-ui-subtitle font-bold tracking-tight text-ink">{title}</h1>{actions&&<div className="flex shrink-0 flex-nowrap gap-2">{actions}</div>}</header>}
export function Action({children,onClick,variant='primary',disabled=false,type='button',className=''}:{children:React.ReactNode;onClick?:()=>void;variant?:'primary'|'secondary'|'ghost'|'danger';disabled?:boolean;type?:'button'|'submit';className?:string}){return <Button type={type} variant={variant} className={className} onClick={onClick} disabled={disabled}>{children}</Button>}
export function Subheading({title,extra}:{title:string;extra?:React.ReactNode}){return <div className="mb-3 flex flex-wrap items-center justify-between gap-3"><h3 className="m-0 text-ui-base font-bold tracking-[-.01em] text-ink-soft">{title}</h3>{extra}</div>}
export function FormField({label,children,hint}:{label:string;children:React.ReactNode;hint?:string}){return <label className="flex min-w-0 flex-col gap-2 text-ui-xs font-semibold text-ink-soft"><span>{label}</span>{children}{hint&&<small className="text-ui-tiny font-normal leading-5 text-muted">{hint}</small>}</label>}
export function Empty({icon:Icon=Plus,title,description}:{icon?:any;title:string;description?:string}){return <div className="flex flex-col items-center justify-center gap-2 px-6 py-5 text-center"><Icon size={21} className="text-muted"/><strong className="text-ui-xs font-semibold">{title}</strong>{description&&<p className="max-w-sm text-ui-tiny text-muted">{description}</p>}</div>}
export function StateTag({online,children}:{online?:boolean;children:React.ReactNode}){return <span className={['inline-flex items-center gap-1.5 rounded-md px-2 py-1 text-ui-micro font-semibold',online?'bg-status-success-surface text-status-success':'bg-surface-warm text-ink-muted'].join(' ')}><i className={'size-1.5 rounded-full '+(online?'bg-status-success':'bg-muted-faint')}/>{children}</span>}
export function useRemote<T>(endpoint: string | null, initial: T, refreshOnEvent = true) {
 const initialValue = useRef(initial)
 const [state, setState] = useState({endpoint, value: initial, loading: !!endpoint, error: ''})
 const active = useRef<AbortController | null>(null)
 const refreshPending = useRef(false)
 const reload = useCallback(async () => {
  if (!endpoint) return
  active.current?.abort()
  const controller = new AbortController()
  active.current = controller
  try {
   const value = await get<T>(endpoint, controller.signal)
   if (!controller.signal.aborted) setState({endpoint, value, loading: false, error: ''})
  } catch (e) {
   if (!controller.signal.aborted) setState(previous => ({
    endpoint, value: previous.endpoint === endpoint ? previous.value : initialValue.current,
    loading: false, error: (e as Error).message,
   }))
  } finally {
   if (active.current === controller) {
    active.current = null
    if (refreshPending.current) {
     refreshPending.current = false
     void reload()
    }
   }
  }
 }, [endpoint])
 useEffect(() => {
  void reload()
  const onRefresh = () => {
   if (active.current) refreshPending.current = true
   else void reload()
  }
  const onScopedRefresh = (event:Event) => {
   const targets=(event as CustomEvent<RefreshScope>).detail?.targets||[]
   if (matchesRefreshTarget(endpoint||undefined,targets)) onRefresh()
  }
  // Owner credentials define the authorization boundary for every remote
  // snapshot, including hooks that suppress ordinary SSE refreshes. Abort
  // old requests before clearing data to block a late, stale 200 response.
  const onOwnerTokenChange = () => {
   active.current?.abort()
   active.current = null
   refreshPending.current = false
   setState({endpoint, value: initialValue.current, loading: !!endpoint, error: ''})
   void reload()
  }
  if (endpoint && refreshOnEvent) {
   window.addEventListener('dominion-refresh', onRefresh)
   window.addEventListener('dominion-data-change',onScopedRefresh)
  }
  window.addEventListener('dominion-owner-token-change',onOwnerTokenChange)
  return () => {
   refreshPending.current = false
   active.current?.abort()
   active.current = null
   window.removeEventListener('dominion-owner-token-change',onOwnerTokenChange)
   window.removeEventListener('dominion-refresh', onRefresh)
   window.removeEventListener('dominion-data-change',onScopedRefresh)
  }
 }, [endpoint, reload, refreshOnEvent])
 const setValue = useCallback((next: React.SetStateAction<T>) => {
  setState(previous => {
   const state = previous.endpoint === endpoint ? previous : {
    endpoint, value: initialValue.current, error: '', loading: !!endpoint,
   }
   return {...state, value: typeof next === 'function' ? (next as (old: T) => T)(state.value) : next}
  })
 }, [endpoint])
 const visible = state.endpoint === endpoint ? state : {
  value: initialValue.current, error: '', loading: !!endpoint,
 }
 return {value: visible.value, loading: visible.loading, error: visible.error, setValue, reload}
}
/** Manual refreshes may name the touched API routes; no arguments preserves
 * the legacy full refresh button behavior. */
export const refresh=(...targets:string[])=>{
 if(!targets.length){window.dispatchEvent(new Event('dominion-refresh'));return}
 window.dispatchEvent(new CustomEvent<RefreshScope>('dominion-data-change',{
  detail:{targets,sessions:[],rooms:[]}
 }))
}
export function Notice({message,onRetry,retrying=false}:{message:string;onRetry?:()=>void;retrying?:boolean}){return message?<div role="alert" className="my-3 flex items-center justify-between gap-3 rounded-lg border border-status-danger/30 bg-status-danger-surface px-3 py-2 text-ui-xs text-status-danger"><span>{message}</span>{onRetry&&<Button variant="ghost" size="sm" disabled={retrying} onClick={onRetry}>{retrying?'…':t('common.retry')}</Button>}</div>:null}

/** Folded detail block: one quiet summary line, content behind it.
 * Consumer screens hide secondary controls here instead of stacking
 * them on the default surface. */
export function Folded({label,children,className='',summaryClassName='cursor-pointer text-ui-tiny text-muted'}:{label:React.ReactNode;children:React.ReactNode;className?:string;summaryClassName?:string}){
 return <details className={className||undefined}><summary className={summaryClassName}>{label}</summary>{children}</details>
}
/** Success banner shared by pages that report a finished action. */
export function SuccessNotice({children}:{children:React.ReactNode}){
 return children?<div role="status" className="my-3 flex items-center gap-2 rounded-xl border border-status-success/30 bg-status-success-surface p-3 text-sm text-status-success"><Check size={16}/>{children}</div>:null
}
/** Inline error line under a panel heading. */
export function ErrorText({children}:{children:React.ReactNode}){
 return children?<p role="alert" className="mb-2 text-ui-xs text-status-danger">{children}</p>:null
}
/** White section card used by settings-side panels. */
export function SectionCard({children,className='mt-4 rounded-xl border border-divider bg-white px-4 py-3'}:{children:React.ReactNode;className?:string}){
 return <section className={className}>{children}</section>
}

/** Label/value stat tile; `mini` is the compact soft variant. */
export function StatCard({label,value,mini=false,className=''}:{label:React.ReactNode;value:React.ReactNode;mini?:boolean;className?:string}){
 return mini
  ?<div className={'rounded-lg bg-surface-soft p-2.5 '+className}><div className="text-ui-micro text-muted">{label}</div><strong className="text-ui-sm text-ink-soft">{value}</strong></div>
  :<div className={'rounded-xl border border-divider bg-surface p-3 '+className}><div className="text-ui-micro text-muted">{label}</div><strong className="mt-1 block text-ui-sm text-ink">{value}</strong></div>
}
