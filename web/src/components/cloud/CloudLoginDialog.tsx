import type {RefObject} from 'react'
import {CloudEmailLogin} from '../CloudEmailLogin'
import {DialogBackdrop,DialogPanel} from '../Dialog'

type Props={
 onClose:()=>void
 onNativeGoogle:()=>void
 onEmailSuccess:(token:string)=>Promise<void>
 googleButton:RefObject<HTMLDivElement|null>
 desktopGoogleReady:boolean
 nativeFlow:string
 busy:boolean
 googleClientId:string
 emailReady:boolean
 cloudUrl:string
 message:string
}

/** One accessible authentication dialog for browser, Tauri and email sign-in. */
export function CloudLoginDialog({onClose,onNativeGoogle,onEmailSuccess,googleButton,desktopGoogleReady,nativeFlow,busy,googleClientId,emailReady,cloudUrl,message}:Props){
 return <DialogBackdrop className="!z-[100]" onDismiss={onClose}>
  <DialogPanel aria-label="DOMINION 가입 및 로그인" className="!max-w-sm p-5">
   <div className="flex items-center justify-between gap-3"><strong className="text-base">DOMINION 가입 · 로그인</strong><button type="button" onClick={onClose} aria-label="닫기" className="rounded-lg border px-3 py-1">닫기</button></div>
   <p className="my-3 text-[12px] text-muted">처음 인증하면 자동 가입됩니다. 로그인 없이도 로컬 모델과 개인 API를 사용할 수 있습니다.</p>
   <div className="flex flex-col items-start gap-3">
    {desktopGoogleReady?
     <button type="button" onClick={onNativeGoogle} disabled={busy||Boolean(nativeFlow)} className="w-full rounded-lg border border-[#DADCE0] bg-white px-4 py-3 text-[13px] font-semibold text-[#1F1F1F] disabled:opacity-60">
      {nativeFlow?'Google 인증 완료를 기다리는 중…':'Google로 계속하기'}
     </button>
     :googleClientId?<div ref={googleButton} aria-label="Google 계정으로 계속하기"/>:<button type="button" disabled className="w-full rounded-lg border px-4 py-2 text-[12px] opacity-60">Google로 계속하기 · 설정 확인 중</button>}
    <p className="text-[11px] text-muted">Google 계정으로 가입하고 로그인합니다. 비밀번호는 DOMINION에 입력하지 않습니다.</p>
    {emailReady&&<CloudEmailLogin cloudUrl={cloudUrl} onSuccess={onEmailSuccess}/>}
    {message&&<p role="status" className="text-[12px] text-[#9A3C29]">{message}</p>}
   </div>
  </DialogPanel>
 </DialogBackdrop>
}
