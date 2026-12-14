import {useEffect,useState} from 'react'
import {RefreshCw,Download} from 'lucide-react'
import {Button} from './Primitives'
import {Panel,Subheading,useRemote} from './UI'
import {get,post} from '../api'
import {useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'

type VersionInfo={supported:boolean;available:boolean;local?:string;remote?:string;running?:string;reason?:string}
type Job={id:string;kind:string;status:string;error?:string;logs?:string[]}

export function AppUpdatePanel(){
 useLocale()
 const version=useRemote<VersionInfo>('/api/dev/update',{supported:false,available:false})
 const [jobId,setJobId]=useState('')
 const [busy,setBusy]=useState(false)
 const [message,setMessage]=useState('')
 const [error,setError]=useState('')
 useEffect(()=>{
  if(!jobId)return
  let attempts=0,closed=false
  const handle=setInterval(()=>{
   void get<Job>('/api/dev/jobs/'+jobId).then(job=>{
    if(closed)return
    attempts=0
    if(job.status==='completed'){
     clearInterval(handle)
     setBusy(false)
     setMessage(tx('appupd.the.update.has.been.built.the.engine.wil.ffc8ce'))
     void version.reload()
    }else if(job.status==='failed'){
     clearInterval(handle)
     setBusy(false)
     setError(job.error||tx('appupd.could.not.complete.the.update.f42ef7'))
    }
   }).catch(()=>{
    if(closed)return
    if(++attempts>90){
     clearInterval(handle);setBusy(false)
     setError(tx('appupd.could.not.check.the.update.status.please.42e312'))
    }else setMessage(tx('appupd.an.update.or.engine.restart.is.in.progre.9accf7'))
   })
  },1500)
  return()=>{closed=true;clearInterval(handle)}
 },[jobId])
 const apply=async()=>{
  if(busy||!version.value.supported)return
  if(!window.confirm(tx('appupd.this.will.update.dominion.and.restart.th.7f9275')))return
  setBusy(true);setError('');setMessage(tx('appupd.preparing.the.new.version.22ed18'))
  try{
   const result=await post<{id:string}>('/api/dev/update',{})
   setJobId(result.id)
  }catch(e){setBusy(false);setMessage('');setError((e as Error).message)}
 }
 return <Panel className="min-w-0 p-5">
  <Subheading title={tx('appupd.update.4f72dd')} extra={<Button type="button" size="sm" variant="ghost" disabled={busy} onClick={()=>void version.reload()}><RefreshCw size={14}/> {tx('appupd.check.468266')}</Button>}/>
  <p className="text-ui-xs leading-5 text-muted-strong">{version.value.available?tx('appupd.a.new.version.is.available.installing.it.061cb2'):version.value.supported?tx('appupd.you.are.on.the.latest.version.e3a372'):tx('appupd.this.installation.cannot.be.updated.from.105bdb')}</p>
  {message&&<p role="status" className="mt-2 text-ui-tiny text-ink-muted">{message}</p>}
  {error&&<p role="alert" className="mt-2 text-ui-tiny text-status-danger">{error}</p>}
  {version.value.supported&&<Button type="button" variant="primary" className="mt-3" disabled={busy||!version.value.available} onClick={()=>void apply()}><Download size={15}/> {busy?tx('appupd.updating.a33bd4'):tx('appupd.update.and.restart.79c231')}</Button>}
 </Panel>
}
