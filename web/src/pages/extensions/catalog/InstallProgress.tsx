import {useEffect,useState} from 'react'
import {Check,LoaderCircle,X} from 'lucide-react'
import {Button} from '../../../components/Primitives'
import {DialogBackdrop,DialogPanel} from '../../../components/Dialog'
import {Notice} from '../../../components/UI'
import type {Installation} from './usePluginInstall'

export function InstallProgress({operation,en,onClose}:{operation:Installation;en:boolean;onClose:()=>void}){
 const [now,setNow]=useState(Date.now())
 useEffect(()=>{if(operation.status!=='running')return;const timer=setInterval(()=>setNow(Date.now()),1000);return()=>clearInterval(timer)},[operation.status])
 return <DialogBackdrop onDismiss={onClose}><DialogPanel aria-label={en?'Installation progress':'설치 진행 상황'} className="plugin-install-progress !max-w-xl"><div className="plugin-install-progress__header"><strong>{en?'Installation progress':'설치 진행 상황'}</strong><span>{Math.floor(((operation.finishedAt||now)-operation.startedAt)/1000)}{en?'s':'초'}</span><Button variant="ghost" size="icon" onClick={onClose} aria-label={en?'Close installation progress':'설치 진행 상황 닫기'}><X size={17}/></Button></div><ul className="plugin-install-progress__activities">{operation.activities.map((activity,index)=><li key={index} className="plugin-install-progress__activity">{activity.status==='completed'||!activity.status&&operation.status==='completed'?<Check size={22} className="text-emerald-700"/>:activity.status!=='failed'&&operation.status==='running'?<LoaderCircle size={22} className="animate-spin text-brand"/>:<X size={22} className="text-rose-700"/>}<span>{activity.label}</span></li>)}</ul>{operation.status==='completed'&&<p role="status" className="mt-4 font-semibold text-emerald-800">{en?'Installed and applied':'설치 및 적용 완료'}</p>}<Notice message={operation.error||''}/></DialogPanel></DialogBackdrop>
}
