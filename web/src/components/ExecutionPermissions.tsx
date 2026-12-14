import {useEffect,useState} from 'react'
import {createPortal} from 'react-dom'
import {Check,ChevronDown,ShieldAlert,ShieldCheck} from 'lucide-react'
import {get,post} from '../api'
import {Button} from './Primitives'
import {useAnchoredPanel} from '../hooks/useAnchoredPanel'
import {matchesRefreshTarget,type RefreshScope} from '../refreshEvents'
import {t,useLocale,type LocaleKey} from '../i18n'
import {tx} from '../i18n/uiExtra'

type PermissionMode='plan'|'request'|'workspace'|'auto'|'full'
const permissionCopy:Record<PermissionMode,{label:LocaleKey;detail:LocaleKey}>={
 plan:{label:'chat.perm.plan.label',detail:'chat.perm.plan.detail'},
 request:{label:'chat.perm.request.label',detail:'chat.perm.request.detail'},
 workspace:{label:'chat.perm.workspace.label',detail:'chat.perm.workspace.detail'},
 auto:{label:'chat.perm.auto.label',detail:'chat.perm.auto.detail'},
 full:{label:'chat.perm.full.label',detail:'chat.perm.full.detail'}
}
/** Shared by direct and group chat; changing modes never changes policy by itself. */
export function ExecutionPermissions({open,onOpenChange,onError,onChanged,active=true}:{open:boolean;onOpenChange:(open:boolean)=>void;onError:(error:string)=>void;onChanged?:(label:string)=>void;active?:boolean}){
 useLocale()
 const [permissionMode,setPermissionMode]=useState<PermissionMode>('request'),[permissionBusy,setPermissionBusy]=useState(false),[policy,setPolicy]=useState<{autoApprove?:string[];autoApproveMcp?:boolean}>({})
 const permissionPanel=useAnchoredPanel(open,()=>onOpenChange(false),340,'top')
 useEffect(()=>{
  if(!active)return
  const controller=new AbortController()
  let latest=0
  const load=()=>{
   const request=++latest
   get<{autoApprove?:string[];autoApproveAll?:boolean;autonomyLevel?:string;permissionMode?:string}>('/api/policy',controller.signal).then(p=>{
    if(!controller.signal.aborted&&request===latest)
     {setPolicy(p);setPermissionMode(p.permissionMode==='plan'?'plan':p.permissionMode==='full'||p.autonomyLevel==='full'?'full':p.permissionMode==='auto'||p.autonomyLevel==='maximum'?'auto':(p.autoApprove||[]).includes('workspace_write')?'workspace':'request')}
   }).catch(()=>{})
  }
  const onPolicyChanged=(event:Event)=>{
   const targets=(event as CustomEvent<RefreshScope>).detail?.targets||[]
   if(matchesRefreshTarget('/api/policy',targets))load()
  }
  load()
  window.addEventListener('dominion-data-change',onPolicyChanged)
  return()=>{controller.abort();window.removeEventListener('dominion-data-change',onPolicyChanged)}
 },[active,open])
 const changePermission=async(mode:PermissionMode)=>{
  if(permissionBusy)return
  if(mode==='full'&&!window.confirm(t('chat.perm.fullConfirm')))return
  setPermissionBusy(true);onError('')
  try{
   // Patch only the mode fields; per-tool approvals set in Operations
   // must survive a chat permission-mode change.
   const kept=policy.autoApprove||[]
   await post('/api/policy',mode==='full'?{id:'default',autoApproveAll:false,autonomyLevel:'full',permissionMode:'full'}
    :mode==='auto'?{id:'default',autoApproveAll:false,autonomyLevel:'maximum',permissionMode:'auto'}
    :mode==='workspace'?{id:'default',autoApprove:[...new Set([...kept,'workspace_write'])],autoApproveAll:false,autonomyLevel:'minimum',permissionMode:'acceptEdits'}
    :mode==='plan'?{id:'default',autoApproveAll:false,autonomyLevel:'minimum',permissionMode:'plan'}
    :{id:'default',autoApprove:kept.filter(name=>name!=='workspace_write'),autoApproveAll:false,autonomyLevel:'minimum',permissionMode:'default'})
   setPermissionMode(mode);onOpenChange(false)
   onChanged?.(t(permissionCopy[mode].label))
  }catch(e){onError((e as Error).message)}finally{setPermissionBusy(false)}
 }
 const activePermission=permissionCopy[permissionMode]
 return <div className="relative">
  <Button type="button" variant="ghost" ref={permissionPanel.trigger} onClick={()=>onOpenChange(!open)}
   className={'inline-flex !min-h-9 items-center gap-2 !rounded-lg !border-0 !px-3 !text-ui-xs font-semibold [&>svg]:shrink-0 max-[767px]:max-w-[108px] '+(permissionMode==='full'||permissionMode==='auto'?'!bg-status-warning-surface text-status-warning-ink hover:!bg-status-warning-surface':open?'!bg-surface-soft text-ink-muted':'text-muted opacity-50 hover:!bg-surface-soft hover:text-ink-muted hover:opacity-100 focus-visible:opacity-100')}
   title={t(activePermission.detail)} aria-label={t('chat.permissions')+': '+t(activePermission.label)} aria-expanded={open} aria-haspopup="dialog">
   {permissionMode==='full'||permissionMode==='auto'?<ShieldAlert size={16}/>:<ShieldCheck size={16}/>}
   <ChevronDown size={14}/>
  </Button>
  {open&&permissionPanel.position&&createPortal(
   <div ref={permissionPanel.panel} style={permissionPanel.position} role="dialog" aria-label={t('chat.permissions')}
    className="z-[80] max-w-full overflow-y-auto overscroll-contain rounded-2xl border border-divider bg-surface p-3 shadow-xl">
    <div className="border-b border-divider px-2 pb-3">
     <h3 className="text-ui-body font-bold text-ink-soft">{t('chat.permissions')}</h3>
     <p className="mt-1 text-ui-xs leading-5 text-muted">{t('chat.permissionsDesc')}</p>
    </div>
    <div className="space-y-1 pt-2">
     {(['plan','request','workspace','auto','full'] as PermissionMode[]).map(mode=>
      <Button type="button" variant="ghost" key={mode} disabled={permissionBusy}
       aria-pressed={permissionMode===mode} onClick={()=>void changePermission(mode)}
       className={'flex w-full !min-h-16 items-start gap-3 !justify-start rounded-xl !border-0 px-3 py-3 text-left hover:bg-surface-warm focus-visible:outline-2 focus-visible:outline-offset-2 '+(permissionMode===mode?'!bg-surface-active':'')}>
       <span className={'mt-1 grid size-5 shrink-0 place-items-center rounded-full border '+(permissionMode===mode?'border-brand bg-brand text-white':'border-divider-warm')}>
        {permissionMode===mode&&<Check size={13}/>}
       </span>
       <span className="min-w-0 flex-1">
        <strong className={'block text-ui-sm '+(mode==='full'?'text-status-warning-ink':'text-ink-warm')}>
         {t(permissionCopy[mode].label)}
        </strong>
        <small className="mt-1 block text-ui-xs leading-5 text-muted">
         {t(permissionCopy[mode].detail)}
        </small>
       </span>
       {permissionMode===mode&&<span className="shrink-0 text-ui-tiny font-bold text-brand-warm">
        {tx('common.active')}
       </span>}
      </Button>
     )}
    </div>
   </div>,document.body)}
 </div>
}
