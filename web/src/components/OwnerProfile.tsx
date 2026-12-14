import {createContext,useContext,useEffect,useState,type ReactNode} from 'react'
import {Check,ImagePlus,LoaderCircle,Pencil,UserRound,X} from 'lucide-react'
import {get,post} from '../api'
import {Button,TextInput} from './Primitives'
import {tx} from '../i18n/uiExtra'

export type OwnerProfile={id?:string;name:string;avatar:string;updatedAt?:string|null}
export const defaultOwnerProfile:OwnerProfile={name:tx('ownerprof.me.811e02'),avatar:''}

type OwnerProfileState={profile:OwnerProfile;setProfile:(profile:OwnerProfile)=>void}
const OwnerProfileContext=createContext<OwnerProfileState>({
 profile:defaultOwnerProfile,setProfile:()=>{}
})
export const useOwnerProfile=()=>useContext(OwnerProfileContext)
export function OwnerProfileProvider({children}:{children:ReactNode}){
 const [profile,setProfile]=useState<OwnerProfile>(defaultOwnerProfile)
 useEffect(()=>{
  let live=true
  const load=()=>{void get<OwnerProfile>('/api/settings/owner-profile')
   .then(value=>{if(live)setProfile(value)}).catch(()=>{})}
  load()
  const onFocus=()=>{if(document.visibilityState==='visible')load()}
  window.addEventListener('focus',onFocus)
  return()=>{live=false;window.removeEventListener('focus',onFocus)}
 },[])
 return <OwnerProfileContext.Provider value={{profile,setProfile}}>{children}</OwnerProfileContext.Provider>
}

/** One owner identity, shared by the workspace, chats and multi-agent rooms. */
export function OwnerAvatar({profile,size='normal',className=''}:{profile:OwnerProfile;size?:'small'|'normal';className?:string}){
 return <span className={'inline-grid shrink-0 place-items-center overflow-hidden rounded-xl bg-divider text-ink-muted '+(size==='small'?'size-7':'size-9')+' '+className}>
  {profile.avatar?<img src={profile.avatar} alt="" className="h-full w-full object-cover"/>:<UserRound size={size==='small'?15:19}/>}
 </span>
}

export function OwnerProfileEditor({compact=false}:{compact?:boolean}){
 const {profile,setProfile}=useOwnerProfile()
 const [open,setOpen]=useState(false),[name,setName]=useState(profile.name),[avatar,setAvatar]=useState(profile.avatar)
 const [working,setWorking]=useState(false),[error,setError]=useState('')
 useEffect(()=>{if(!open){setName(profile.name);setAvatar(profile.avatar)}},[profile,open])
 const close=()=>{setOpen(false);setError('')}
 const save=async()=>{
  if(!name.trim()){setError(tx('ownerprof.enter.a.display.name.62a32c'));return}
  setWorking(true);setError('')
  try{
   const next=await post<OwnerProfile>('/api/settings/owner-profile',{name:name.trim(),avatar})
   setProfile(next);close()
  }catch(e){setError((e as Error).message)}finally{setWorking(false)}
 }
 const upload=(file?:File)=>{
  if(!file)return
  if(!['image/png','image/jpeg','image/webp'].includes(file.type)){setError(tx('ownerprof.choose.a.png.jpeg.or.webp.0d117c'));return}
  if(file.size>1024*1024){setError(tx('ownerprof.the.image.must.be.1mb.or.282355'));return}
  const reader=new FileReader()
  reader.onload=()=>{setAvatar(String(reader.result||''));setError('')}
  reader.onerror=()=>setError(tx('ownerprof.could.not.read.the.image.37d826'))
  reader.readAsDataURL(file)
 }
 return <div className={compact?'relative shrink-0':'relative shrink-0 border-t border-divider-warm p-3'}>
  <Button variant="bare" type="button" onClick={()=>setOpen(x=>!x)} aria-expanded={open} aria-label={tx('ownerprof.edit.my.profile.b409ba')} title={tx('ownerprof.my.profile.28ebb6')}
   className={compact?'flex items-center rounded-xl p-1 hover:bg-surface-warm':'group flex w-full items-center gap-2.5 rounded-xl px-2 py-2 text-left hover:bg-divider'}>
   <OwnerAvatar profile={profile} size={compact?'small':'normal'}/>
   {!compact&&<><span className="min-w-0 flex-1"><strong className="block truncate text-ui-xs text-ink-soft">{profile.name}</strong><small className="block text-ui-micro text-muted">{tx('ownerprof.my.profile.28ebb6')}</small></span>
   <Pencil size={13} className="text-muted group-hover:text-brand-hover"/></>}
  </Button>
  {open&&<div role="dialog" aria-label={tx('ownerprof.my.profile.28ebb6')} className={'absolute z-[70] w-[min(304px,calc(100vw-24px))] rounded-2xl border border-divider-strong bg-surface p-4 shadow-popover '+(compact?'right-0 top-full mt-2':'bottom-full left-3')}>
   <div className="mb-3 flex items-center justify-between"><strong className="text-ui-sm text-ink-soft">{tx('ownerprof.my.profile.28ebb6')}</strong><Button type="button" variant="bare" aria-label={tx('ownerprof.close.94b7db')} onClick={close} className="grid size-9 shrink-0 place-items-center rounded-lg hover:bg-surface-warm"><X size={16}/></Button></div>
   <div className="mb-3 flex items-center gap-3">
    <OwnerAvatar profile={{name,avatar}} className="!size-14"/>
    <label className="flex cursor-pointer items-center gap-1.5 rounded-lg border border-divider bg-white px-2.5 py-2 text-ui-tiny font-semibold hover:bg-surface-soft"><ImagePlus size={14}/> {tx('ownerprof.change.image.ddbf08')}
     <input type="file" accept="image/png,image/jpeg,image/webp" className="sr-only" onChange={e=>{upload(e.target.files?.[0]);e.target.value=''}}/>
    </label>
    {avatar&&<Button type="button" variant="bare" onClick={()=>setAvatar('')} className="text-ui-tiny text-brand-hover">{tx('ownerprof.remove.11f2aa')}</Button>}
   </div>
   <label className="block text-ui-tiny font-semibold text-muted-strong">{tx('ownerprof.display.name.7be993')}</label>
   <TextInput value={name} maxLength={60} onChange={e=>setName(e.target.value)} className="mt-1 w-full" onKeyDown={e=>{if(e.key==='Enter')void save()}}/>
   {error&&<p role="alert" className="mt-2 text-ui-tiny text-status-danger">{error}</p>}
   <Button type="button" variant="primary" onClick={()=>void save()} disabled={working||!name.trim()} className="mt-3 flex w-full items-center justify-center gap-1.5">
    {working?<LoaderCircle size={14} className="animate-spin"/>:<Check size={14}/>} {tx('ownerprof.save.1f1712')}
   </Button>
  </div>}
 </div>
}
