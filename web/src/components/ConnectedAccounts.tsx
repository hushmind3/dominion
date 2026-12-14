import {useCallback,useEffect,useState} from 'react'
import {CheckCircle2,Copy,ExternalLink,Github,Link2,RefreshCcw,Settings2,Unlink} from 'lucide-react'
import {del,get,openOAuth,post} from '../api'
import {Action,Notice,Panel,StateTag,useRemote} from './UI'
import {t} from '../i18n'
import {statusLabel} from './StatusPill'

type Provider={id:string;name:string;configured:boolean;connected:boolean;account?:string|null;scope?:string;callback?:string;credentialSource?:'application'|'local'|'github-cli'|'missing'}
type Account={provider:string;displayName:string;hasToken:boolean;scopes:string}
type CliLogin={source:string;status:string;message?:string;url?:string|null;userCode?:string|null;requiresInput?:boolean}

export function ConnectedAccounts(){
 const providers=useRemote<Provider[]>('/api/oauth/providers',[])
 const accounts=useRemote<Account[]>('/api/oauth/connections',[])
 const [busy,setBusy]=useState<string|null>(null)
 const [error,setError]=useState('')
 const [notice,setNotice]=useState('')
 const [githubCli,setGithubCli]=useState<CliLogin|null>(null)
 const [appClientId,setAppClientId]=useState('')
 const [appSecret,setAppSecret]=useState('')
 const [appSaving,setAppSaving]=useState(false)
 useEffect(()=>{
  if(!githubCli||['completed','failed','cancelled'].includes(githubCli.status))return
  let disposed=false
  const timer=window.setInterval(()=>{
   void get<CliLogin>('/api/providers/cli/github/login/status').then(next=>{
    if(disposed)return
    setGithubCli(next)
    if(next.status==='completed'){refresh();setNotice(t('conn.quick.githubCliSuccess'))}
    if(next.status==='failed')setError(next.message||t('conn.quick.githubCliFailure'))
   }).catch(e=>{if(!disposed)setError((e as Error).message)})
  },1200)
  return ()=>{disposed=true;window.clearInterval(timer)}
 },[githubCli?.status])

 const refresh=useCallback(()=>{void providers.reload();void accounts.reload()},[providers.reload,accounts.reload])
 useEffect(()=>{window.addEventListener('focus',refresh);return ()=>window.removeEventListener('focus',refresh)},[refresh])
 const connect=async(id:string)=>{
  setBusy(id);setError('');setNotice('')
  try{
   if(!providers.value.find(p=>p.id===id)?.configured){
    const result=await post<CliLogin>('/api/providers/cli/github/login',{})
    setGithubCli(result)
    if(result.status==='completed'){refresh();setNotice(t('conn.quick.githubCliSuccess'))}
    return
   }
   await openOAuth(id)
   setNotice(t('conn.quick.authorizeOpened'))
  }
  catch(e){setError((e as Error).message)}
  finally{setBusy(null)}
 }
 const disconnect=async(id:string)=>{
  if(!window.confirm(t('conn.quick.disconnectConfirm')))return
  setBusy(id);setError('');setNotice('')
  try{await del('/api/oauth/'+encodeURIComponent(id));refresh()}
  catch(e){setError((e as Error).message)}
  finally{setBusy(null)}
 }
 const ordered=providers.value.filter(provider=>provider.id==='github')
 const saveGithubApp=async()=>{
  if(appSaving||!appClientId.trim()||!appSecret.trim())return
  setAppSaving(true);setError('');setNotice('')
  try{
   await post('/api/oauth/providers/github',{clientId:appClientId.trim(),clientSecret:appSecret.trim()})
   setAppClientId('');setAppSecret('')
   refresh();setNotice(t('conn.oauthAppSaved'))
  }catch(error){setError((error as Error).message)}
  finally{setAppSaving(false)}
 }
 return <div className="space-y-5">
  <div className="flex flex-wrap items-center justify-between gap-3">
   <div><h2 className="text-ui-heading font-bold tracking-tight text-ink">{t('conn.quick.title')}</h2>
    <p className="mt-2 max-w-2xl text-ui-sm leading-6 text-muted">{t('conn.quick.description')}</p></div>
   <Action variant="secondary" onClick={refresh}><RefreshCcw size={16}/>{t('conn.quick.refresh')}</Action>
  </div>
  {providers.error&&<Notice message={providers.error}/>}
  {accounts.error&&<Notice message={accounts.error}/>}
  {error&&<Notice message={error}/>}
  {notice&&<p role="status" className="rounded-xl border border-feature-positive-border bg-feature-positive-surface p-3 text-sm text-emerald-800">{notice}</p>}
  {githubCli&&<Panel className="p-5">
   <div className="flex flex-wrap items-start justify-between gap-3">
    <div><h3 className="text-base font-bold text-ink">{t('conn.quick.githubCliTitle')}</h3>
     <p role="status" className="mt-1 text-sm text-muted">{githubCli.message||t('conn.quick.githubCliStarting')}</p></div>
    <StateTag online={githubCli.status==='completed'}>{statusLabel(githubCli.status)}</StateTag>
   </div>
   {githubCli.userCode&&<div className="mt-4 flex flex-wrap items-center justify-between gap-3 rounded-xl bg-surface-active p-4">
    <div className="min-w-0">
     <p className="text-xs font-semibold text-muted">{t('conn.quick.githubCliCode')}</p>
     <code className="mt-2 block select-all break-all text-xl font-bold tracking-widest text-ink">{githubCli.userCode}</code>
    </div>
    <Action variant="secondary" onClick={()=>{
     void navigator.clipboard.writeText(githubCli.userCode||'').then(()=>
      setNotice(t('conn.quick.githubCliCode')+' ✓')).catch(e=>setError((e as Error).message))
    }}><Copy size={15}/>{t('conn.quick.githubCliCode')}</Action>
   </div>}
   {githubCli.status!=='completed'&&githubCli.status!=='failed'&&githubCli.status!=='cancelled'&&<div className="mt-4 flex flex-wrap gap-2">
    {githubCli.userCode&&<a href={githubCli.url||'https://github.com/login/device'} target="_blank" rel="noopener noreferrer" className="inline-flex items-center gap-2 rounded-xl bg-ink px-4 py-2 text-sm font-semibold text-white" ><ExternalLink size={16}/>{t('conn.quick.githubCliOpen')}</a>}
    <Action variant="secondary" onClick={()=>{void post('/api/providers/cli/github/login/input',{input:'enter'}).catch(e=>setError((e as Error).message))}}>{t('conn.quick.githubCliContinue')}</Action>
    <Action variant="ghost" onClick={()=>{void post('/api/providers/cli/github/login/cancel',{}).then(()=>setGithubCli(null)).catch(e=>setError((e as Error).message))}}>{t('conn.cancel')}</Action>
   </div>}
  </Panel>}
  <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
   {ordered.map(provider=>{
    const account=accounts.value.find(a=>a.provider===provider.id&&a.hasToken)
    const ready=Boolean(account)
    const title=provider.name||'GitHub'
    return <Panel key={provider.id} className="flex flex-col gap-4 p-5">
     <div className="flex items-start justify-between gap-3">
      <span className="grid size-12 place-items-center rounded-xl bg-brand-subtle text-brand"><Github size={27}/></span>
      <StateTag online={ready}>{ready?t('conn.quick.connected'):provider.configured?t('conn.quick.notConnected'):t('conn.quick.unavailable')}</StateTag>
     </div>
     <div><h3 className="text-lg font-bold text-ink">{title}</h3>
      <p className="mt-1 text-ui-sm leading-6 text-muted">{t('conn.quick.githubDescription')}</p></div>
     {ready&&<p className="flex items-center gap-2 text-sm font-medium text-emerald-700"><CheckCircle2 size={17}/>{account?.displayName||provider.account||title}</p>}
     {!provider.configured&&<p className="text-xs leading-5 text-amber-800">{t('conn.quick.githubCliFallback')}</p>}
     {!provider.configured&&<a href="https://cli.github.com/" target="_blank" rel="noopener noreferrer" className="text-xs font-semibold text-brand underline">{t('conn.quick.githubCliInstall')}</a>}
     <div className="mt-auto flex flex-wrap gap-2 border-t border-divider-soft pt-4">
      <Action disabled={busy!==null} onClick={()=>{void connect(provider.id)}}><Link2 size={17}/>{busy===provider.id?t('conn.quick.opening'):ready?t('conn.quick.reconnect'):!provider.configured?t('conn.quick.githubCliConnect'):t('conn.quick.connect')}<ExternalLink size={14}/></Action>
      {ready&&<Action variant="secondary" disabled={busy!==null} onClick={()=>{void disconnect(provider.id)}}><Unlink size={15}/>{t('conn.quick.disconnect')}</Action>}
     </div>
     <details className="border-t border-divider-soft pt-3">
      <summary className="flex cursor-pointer items-center gap-2 text-xs font-semibold text-muted"><Settings2 size={14}/>{t('conn.oauthAppSetup')}</summary>
      <div className="mt-3 grid gap-3">
       <p className="text-xs leading-5 text-muted">{t('conn.oauthAppHint')}</p>
       <label className="text-xs">{t('conn.oauthRedirectUri')}<code className="mt-1 block break-all rounded-lg bg-surface-soft p-2">{provider.callback||''}</code></label>
       <label className="text-xs">{t('conn.oauthClientId')}<input className="mt-1 w-full rounded-lg border border-divider p-2" autoComplete="off" value={appClientId} disabled={appSaving} onChange={e=>setAppClientId(e.target.value)}/></label>
       <label className="text-xs">{t('conn.oauthClientSecret')}<input className="mt-1 w-full rounded-lg border border-divider p-2" autoComplete="new-password" type="password" value={appSecret} disabled={appSaving} onChange={e=>setAppSecret(e.target.value)}/></label>
       <Action disabled={appSaving||!appClientId.trim()||!appSecret.trim()} onClick={()=>void saveGithubApp()}>{t('conn.oauthAppSave')}</Action>
      </div>
     </details>
    </Panel>
   })}
  </div>
  <p className="text-xs leading-6 text-muted">{t('conn.quick.renewal')}</p>
 </div>
}
