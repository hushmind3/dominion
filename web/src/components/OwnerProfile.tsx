import {createContext,useCallback,useContext,useEffect,useMemo,useRef,useState,type ReactNode} from 'react'
import {Check,ImagePlus,LoaderCircle,Pencil,UserRound,X} from 'lucide-react'
import {get,post} from '../api'
import {Button,TextInput} from './Primitives'
import {createPortal} from 'react-dom'
import {useAnchoredPanel} from '../hooks/useAnchoredPanel'

export type OwnerProfile={id?:string;name:string;avatar:string;updatedAt?:string|null}
export const defaultOwnerProfile:OwnerProfile={name:'나',avatar:''}

type OwnerProfileState={profile:OwnerProfile;setProfile:(profile:OwnerProfile)=>void}
const OwnerProfileContext=createContext<OwnerProfileState>({
 profile:defaultOwnerProfile,setProfile:()=>{}
})
export const useOwnerProfile=()=>useContext(OwnerProfileContext)
export function OwnerProfileProvider({children}:{children:ReactNode}){
 const [profile,updateProfile]=useState<OwnerProfile>(defaultOwnerProfile)
 const revision=useRef(0)
 const setProfile=useCallback((next:OwnerProfile)=>{revision.current+=1;updateProfile(next)},[])
 useEffect(()=>{
  let live=true
  let request:AbortController|undefined
  const load=()=>{
   request?.abort()
   const controller=new AbortController()
   request=controller
   const startedAt=revision.current
   void get<OwnerProfile>('/api/settings/owner-profile',controller.signal)
    .then(value=>{if(live&&!controller.signal.aborted&&revision.current===startedAt)updateProfile(value)}).catch(()=>{})
  }
  load()
  const onFocus=()=>{if(document.visibilityState==='visible')load()}
  const onAuthChanged=()=>{
   revision.current+=1
   updateProfile(defaultOwnerProfile)
   load()
  }
  window.addEventListener('focus',onFocus)
  window.addEventListener('dominion-auth-changed',onAuthChanged)
  return()=>{
   live=false;request?.abort()
   window.removeEventListener('focus',onFocus)
   window.removeEventListener('dominion-auth-changed',onAuthChanged)
  }
 },[])
 const value=useMemo(()=>({profile,setProfile}),[profile,setProfile])
 return <OwnerProfileContext.Provider value={value}>{children}</OwnerProfileContext.Provider>
}

/** One owner identity, shared by the workspace, chats and multi-agent rooms. */
export function OwnerAvatar({profile,size='normal',className=''}:{profile:OwnerProfile;size?:'small'|'normal';className?:string}){
 return <span className={'inline-grid shrink-0 place-items-center overflow-hidden rounded-xl bg-[#E9E2D7] text-[#6C594A] '+(size==='small'?'size-7':'size-9')+' '+className}>
  {profile.avatar?<img src={profile.avatar} alt="" className="h-full w-full object-cover"/>:<UserRound size={size==='small'?15:19}/>}
 </span>
}

export function OwnerProfileEditor({compact=false,active=true}:{compact?:boolean;active?:boolean}){
 const {profile,setProfile}=useOwnerProfile()
 const [open,setOpen]=useState(false),[name,setName]=useState(profile.name),[avatar,setAvatar]=useState(profile.avatar)
 const [working,setWorking]=useState(false),[error,setError]=useState('')
 const ownerEpoch=useRef(0)
 const saveController=useRef<AbortController|null>(null)
 const imageReader=useRef<FileReader|null>(null)
 useEffect(()=>{if(!open){setName(profile.name);setAvatar(profile.avatar)}},[profile,open])
 const close=()=>{setOpen(false);setError('')}
 const panel=useAnchoredPanel(open&&active,close,320,'top')
 useEffect(()=>{if(!active)close()},[active])
 useEffect(()=>{
  const reset=()=>{
   ownerEpoch.current+=1
   saveController.current?.abort()
   imageReader.current?.abort()
   close();setWorking(false)
   setName(defaultOwnerProfile.name);setAvatar(defaultOwnerProfile.avatar)
  }
  window.addEventListener('dominion-auth-changed',reset)
  return ()=>{
   window.removeEventListener('dominion-auth-changed',reset)
   saveController.current?.abort()
   imageReader.current?.abort()
  }
 },[])
 const save=async()=>{
  if(!name.trim()){setError('표시할 이름을 입력하세요.');return}
  if(working)return
  const generation=ownerEpoch.current
  const controller=new AbortController()
  saveController.current=controller
  setWorking(true);setError('')
  try{
   const next=await post<OwnerProfile>('/api/settings/owner-profile',
    {name:name.trim(),avatar},controller.signal)
   if(ownerEpoch.current!==generation||controller.signal.aborted)return
   setProfile(next);close()
  }catch(e){
   if(ownerEpoch.current===generation&&!controller.signal.aborted)setError((e as Error).message)
  }finally{
   if(saveController.current===controller)saveController.current=null
   if(ownerEpoch.current===generation)setWorking(false)
  }
 }
 const upload=(file?:File)=>{
  if(!file)return
  if(!['image/png','image/jpeg','image/webp'].includes(file.type)){setError('PNG/JPEG/WebP 이미지를 선택하세요.');return}
  if(file.size>1024*1024){setError('이미지는 1MB 이하여야 합니다.');return}
  imageReader.current?.abort()
  const generation=ownerEpoch.current
  const reader=new FileReader()
  imageReader.current=reader
  reader.onload=()=>{
   if(ownerEpoch.current!==generation)return
   setAvatar(String(reader.result||''));setError('')
  }
  reader.onerror=()=>{
   if(ownerEpoch.current===generation)setError('이미지를 읽지 못했습니다.')
  }
  reader.readAsDataURL(file)
 }
 return <div className={compact?'relative shrink-0':'relative shrink-0 border-t border-[#E0D8CC] p-3'}>
  <Button ref={panel.trigger} variant="bare" type="button" onClick={()=>setOpen(x=>!x)} aria-expanded={open} aria-haspopup="dialog" aria-label="내 프로필 편집" title="내 프로필"
   className={compact?'flex items-center rounded-xl p-1 hover:bg-[#F3EEE5]':'group flex w-full items-center gap-2.5 rounded-xl px-2 py-2 text-left hover:bg-[#E8E0D3]'}>
   <OwnerAvatar profile={profile} size={compact?'small':'normal'}/>
   {!compact&&<><span className="min-w-0 flex-1"><strong className="block truncate text-[12px] text-[#3A342D]">{profile.name}</strong><small className="block text-[10px] text-[#8A8176]">내 프로필</small></span>
   <Pencil size={13} className="text-[#998B7B] group-hover:text-brand-hover"/></>}
  </Button>
  {open&&active&&panel.position&&createPortal(<div ref={panel.panel} style={panel.position} role="dialog" aria-label="내 프로필" className="z-[90] overflow-y-auto overscroll-contain rounded-2xl border border-[#E7D8C7] bg-surface p-4 shadow-[0_18px_56px_rgba(43,36,29,.2)]">
   <div className="mb-3 flex items-center justify-between"><strong className="text-[13px] text-[#3A342D]">내 프로필</strong><Button type="button" variant="bare" aria-label="닫기" onClick={close} className="rounded-lg p-1 hover:bg-[#F3EEE5]"><X size={16}/></Button></div>
   <div className="mb-3 flex items-center gap-3">
    <OwnerAvatar profile={{name,avatar}} className="!size-14"/>
    <label className="flex cursor-pointer items-center gap-1.5 rounded-lg border border-divider bg-white px-2.5 py-2 text-[11px] font-semibold hover:bg-[#FAF7F1]"><ImagePlus size={14}/> 이미지 변경
     <input type="file" accept="image/png,image/jpeg,image/webp" className="sr-only" onChange={e=>{upload(e.target.files?.[0]);e.target.value=''}}/>
    </label>
    {avatar&&<Button type="button" variant="bare" onClick={()=>setAvatar('')} className="text-[11px] text-brand-hover">제거</Button>}
   </div>
   <label className="block text-[11px] font-semibold text-[#6D6052]">표시 이름</label>
   <TextInput aria-label="표시 이름" value={name} maxLength={60} onChange={e=>setName(e.target.value)} className="mt-1 w-full" onKeyDown={e=>{if(e.key==='Enter'&&!e.nativeEvent.isComposing)void save()}}/>
   {error&&<p role="alert" className="mt-2 text-[11px] text-rose-600">{error}</p>}
   <Button type="button" variant="primary" onClick={()=>void save()} disabled={working||!name.trim()} className="mt-3 flex w-full items-center justify-center gap-1.5">
    {working?<LoaderCircle size={14} className="animate-spin"/>:<Check size={14}/>} 저장
   </Button>
  </div>,panel.trigger.current?.closest('[role="dialog"][aria-modal="true"]')||document.body)}
 </div>
}
