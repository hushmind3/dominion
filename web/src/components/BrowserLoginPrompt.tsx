import {useEffect,useState} from 'react'
import {Globe2, LogIn, X} from 'lucide-react'
import {get, post} from '../api'
import {Button} from './Primitives'
import {DialogBackdrop, DialogPanel} from './Dialog'
import {Notice} from './UI'
import {useLocale} from '../i18n'

type PendingLogin = {id: string; url: string; host: string; reason?: string; startedAt?: number}

/** Global popup shown while a visible Chrome login window waits for the owner.
 * The agent's browser_login tool blocks until the owner clicks Complete or
 * Cancel here, then continues the same turn with the logged-in session. */
export function BrowserLoginPrompt() {
  const english = useLocale() === 'en'
  const [pending, setPending] = useState<PendingLogin | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  useEffect(() => {
    let active = true
    const load = () => {
      get<PendingLogin | null>('/api/browser/login')
        .then(value => { if (active) setPending(value && value.id ? value : null) })
        .catch(() => {})
    }
    const onEvent = (event: Event) => {
      const detail = (event as CustomEvent<PendingLogin>).detail
      if (detail?.id) {
        setPending(detail)
        setError('')
      }
    }
    load()
    const timer = window.setInterval(load, 3000)
    window.addEventListener('dominion-browser-login', onEvent)
    return () => {
      active = false
      window.clearInterval(timer)
      window.removeEventListener('dominion-browser-login', onEvent)
    }
  }, [])

  if (!pending) return null
  const finish = async (allow: boolean) => {
    if (busy) return
    setBusy(true)
    setError('')
    try {
      await post(`/api/browser/login/${encodeURIComponent(pending.id)}/${allow ? 'complete' : 'cancel'}`, {})
      setPending(null)
    } catch (cause) {
      setError((cause as Error).message)
      // A stale popup can be dismissed even if the backend request already ended.
      if ((cause as Error).message.includes('지난 로그인') || (cause as Error).message.includes('없습니다')) setPending(null)
    } finally {
      setBusy(false)
    }
  }

  return <DialogBackdrop onDismiss={() => void finish(false)}>
    <DialogPanel aria-label={english ? 'Browser login request' : '브라우저 로그인 요청'} size="default">
      <div className="flex items-center justify-between border-b border-divider-soft p-4">
        <h2 className="flex items-center gap-2 text-ui-body font-bold"><LogIn size={18}/>{english ? 'Finish signing in in the browser window' : '브라우저 창에서 로그인·인증을 마쳐 주세요'}</h2>
        <Button size="icon" variant="ghost" aria-label={english ? 'Cancel login' : '로그인 취소'} disabled={busy} onClick={() => void finish(false)}><X size={16}/></Button>
      </div>
      <div className="grid gap-3 p-4">
        <div className="rounded-xl border border-divider-soft bg-surface-soft p-3 text-ui-xs">
          <div className="flex items-center gap-2 font-semibold"><Globe2 size={14}/>{pending.host}</div>
          <p className="mt-1 break-all text-muted">{pending.url}</p>
          {pending.reason && <p className="mt-2 text-ink-soft">{pending.reason}</p>}
        </div>
        <p className="text-ui-sm leading-6 text-muted">
          {english
            ? 'In the Chrome window DOMINION just opened, complete sign up, login or verification yourself. Passwords and codes stay in that browser window and are not sent to the model. When done, press Complete below and the assistant continues automatically with the same logged-in session.'
            : 'DOMINION이 방금 연 Chrome 창에서 회원가입·로그인·본인 인증을 직접 진행하세요. 비밀번호와 인증 코드는 그 브라우저 창에서만 입력되며 모델에 전달되지 않습니다. 끝나면 아래 완료를 누르면 비서가 같은 로그인 상태로 작업을 자동으로 이어갑니다.'}
        </p>
        <p className="text-ui-tiny leading-5 text-muted">
          {english
            ? 'Please keep the Chrome window open until you press Complete. Payment or final submission still requires separate approval.'
            : '완료를 누를 때까지 열린 Chrome 창을 닫지 마세요. 결제나 최종 제출은 별도 승인을 다시 받습니다.'}
        </p>
        {error && <Notice message={error}/>}
        <div className="flex flex-wrap justify-end gap-2 border-t border-divider-soft pt-3">
          <Button type="button" variant="ghost" disabled={busy} onClick={() => void finish(false)}>{english ? 'Cancel' : '취소'}</Button>
          <Button type="button" disabled={busy} onClick={() => void finish(true)}><LogIn size={15}/>{busy ? (english ? 'Continuing…' : '이어가는 중…') : (english ? 'Complete and continue' : '완료, 계속 진행')}</Button>
        </div>
      </div>
    </DialogPanel>
  </DialogBackdrop>
}
