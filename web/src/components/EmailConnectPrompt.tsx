import {useCallback,useEffect,useRef,useState} from 'react'
import {Mail,X} from 'lucide-react'
import {get,post} from '../api'
import {Button} from './Primitives'
import {DialogBackdrop,DialogPanel} from './Dialog'
import {Notice,refresh} from './UI'
import {useLocale} from '../i18n'
import {EmailAccountsPanel} from '../pages/operations/EmailAccountsPanel'

type PendingConnect = {id: string; reason?: string; startedAt?: number}

/** Global popup shown while the agent's email_connect tool waits for the owner
 * to add and verify a mailbox. The tool resumes the same turn after Complete. */
export function EmailConnectPrompt() {
  const english = useLocale() === 'en'
  const [pending, setPending] = useState<PendingConnect | null>(null)
  const [accountCount, setAccountCount] = useState<number | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const mounted = useRef(false)
  const seenId = useRef('')

  const refreshAccounts = useCallback(() => {
    get<unknown[]>('/api/settings/email-accounts')
      .then(rows => { if (mounted.current) setAccountCount(Array.isArray(rows) ? rows.length : 0) })
      .catch(() => {})
  }, [])

  useEffect(() => {
    mounted.current = true
    let active = true
    const applyPending = (value: PendingConnect | null) => {
      if (!active) return
      const next = value && value.id ? value : null
      setPending(next)
      if (next && next.id !== seenId.current) {
        seenId.current = next.id
        setError('')
        setAccountCount(null)
        refreshAccounts()
      }
      if (!next) seenId.current = ''
    }
    const load = () => {
      get<PendingConnect | null>('/api/settings/email-accounts/connect')
        .then(value => applyPending(value))
        .catch(() => {})
    }
    const onEvent = (event: Event) => {
      const detail = (event as CustomEvent<PendingConnect>).detail
      if (detail?.id) applyPending(detail)
    }
    load()
    const timer = window.setInterval(load, 3000)
    window.addEventListener('dominion-email-connect', onEvent)
    return () => {
      active = false
      mounted.current = false
      window.clearInterval(timer)
      window.removeEventListener('dominion-email-connect', onEvent)
    }
  }, [refreshAccounts])

  if (!pending) return null

  const finish = async (allow: boolean) => {
    if (busy || !pending) return
    setBusy(true)
    setError('')
    try {
      await post(`/api/settings/email-accounts/connect/${encodeURIComponent(pending.id)}/${allow ? 'complete' : 'cancel'}`, {})
      seenId.current = ''
      setPending(null)
      refresh('/api/settings/email-accounts')
    } catch (cause) {
      setError((cause as Error).message)
      if ((cause as Error).message.includes('지난 이메일 연결') || (cause as Error).message.includes('없습니다')) {
        seenId.current = ''
        setPending(null)
      }
    } finally {
      setBusy(false)
    }
  }

  return <DialogBackdrop onDismiss={() => { if (!busy) void finish(false) }}>
    <DialogPanel aria-label={english ? 'Email connection request' : '이메일 연결 요청'} size="wide">
      <div className="flex items-center justify-between border-b border-divider-soft p-4">
        <h2 className="flex items-center gap-2 text-ui-body font-bold"><Mail size={18}/>{english ? 'Connect your email account' : '이메일 계정을 연결해 주세요'}</h2>
        <Button size="icon" variant="ghost" aria-label={english ? 'Cancel email connection' : '이메일 연결 취소'} disabled={busy} onClick={() => void finish(false)}><X size={16}/></Button>
      </div>
      <div className="grid gap-3 p-4">
        {pending.reason && <div className="rounded-xl border border-divider-soft bg-surface-soft p-3 text-ui-xs text-ink-soft">{pending.reason}</div>}
        <p className="text-ui-sm leading-6 text-muted">
          {english
            ? 'Choose Gmail, Naver or Outlook, enter the address and app password, test the connection and save it below. Passwords stay encrypted in the local vault and are never sent to the model. Press Complete after saving an account and the assistant continues the same request.'
            : '아래에서 Gmail·네이버·Outlook 계정과 앱 비밀번호를 입력해 연결 테스트와 저장을 마치세요. 비밀번호는 금고에 암호화되어 저장되며 모델에 전달되지 않습니다. 계정을 저장한 뒤 완료를 누르면 비서가 같은 요청을 이어서 진행합니다.'}
        </p>
        <EmailAccountsPanel onChanged={() => void refreshAccounts()} />
        {accountCount === 0 && <p role="status" className="text-ui-xs text-muted">
          {english ? 'Save an email account first, then press Complete.' : '아래에서 이메일 계정을 먼저 저장한 뒤 완료를 눌러 주세요.'}
        </p>}
        {error && <Notice message={error}/>}
        <div className="flex flex-wrap justify-end gap-2 border-t border-divider-soft pt-3">
          <Button type="button" variant="ghost" disabled={busy} onClick={() => void finish(false)}>{english ? 'Cancel' : '취소'}</Button>
          <Button type="button" disabled={busy || accountCount === 0} onClick={() => void finish(true)}>
            <Mail size={15}/>{busy ? (english ? 'Continuing…' : '이어가는 중…') : (english ? 'Complete and continue' : '완료, 계속 진행')}
          </Button>
        </div>
      </div>
    </DialogPanel>
  </DialogBackdrop>
}
