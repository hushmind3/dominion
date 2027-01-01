import {useState} from 'react'
import {Mail, Pencil, Plus, Save, ShieldCheck, Trash2, X} from 'lucide-react'
import {del, post} from '../../api'
import {Button, SelectInput, TextInput} from '../../components/Primitives'
import {FormField, Notice, Panel, Subheading, useRemote} from '../../components/UI'
import {useLocale} from '../../i18n'

type EmailAccount = {
  id: string
  provider: string
  providerLabel: string
  email: string
  hasPassword: boolean
  imapHost?: string
  imapPort?: number
  smtpHost?: string
  smtpPort?: number
  hint?: string
  updatedAt?: string
}

const tr = (ko: string, en: string, english: boolean) => (english ? en : ko)
const providerHints: Record<string, {ko: string; en: string}> = {
  gmail: {
    ko: 'Google 계정에서 2단계 인증을 켠 뒤 앱 비밀번호(16자리)를 발급해 입력하세요. 일반 계정 비밀번호는 사용할 수 없고 공백은 자동으로 무시됩니다.',
    en: 'Enable 2-step verification on the Google account and enter a 16-character app password. Regular account passwords do not work; spaces are ignored.',
  },
  naver: {
    ko: '네이버 메일 환경설정에서 IMAP/SMTP 사용을 켜고 앱 비밀번호를 입력하세요.',
    en: 'Enable IMAP/SMTP in Naver Mail settings and enter an app password.',
  },
  outlook: {
    ko: 'Microsoft 계정은 앱 비밀번호 대신 OAuth 로그인이 필요할 수 있습니다.',
    en: 'Microsoft accounts may require OAuth instead of an app password.',
  },
}

/** IMAP/SMTP account form. App passwords are write-only and sealed in the
 * local Vault; the test button surfaces plain-Korean connection errors. */
export function EmailAccountsPanel({onChanged}: {onChanged?: () => void} = {}) {
  const english = useLocale() === 'en'
  const accounts = useRemote<EmailAccount[]>('/api/settings/email-accounts', [])
  const [editingId, setEditingId] = useState('')
  const [provider, setProvider] = useState('gmail')
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [busy, setBusy] = useState('')
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')

  const reset = () => {
    setEditingId('')
    setProvider('gmail')
    setEmail('')
    setPassword('')
  }

  const edit = (account: EmailAccount) => {
    setEditingId(account.id)
    setProvider(account.provider)
    setEmail(account.email)
    setPassword('')
    setError('')
    setNotice('')
  }

  const test = async () => {
    if (busy) return
    if (!email.trim() || (!editingId && !password)) {
      setError(tr('이메일 주소와 앱 비밀번호를 입력하세요.', 'Enter the email address and app password.', english))
      return
    }
    setBusy('test')
    setError('')
    setNotice('')
    try {
      const body: Record<string, unknown> = {provider, email: email.trim()}
      if (editingId) body.id = editingId
      if (password) body.password = password
      const result = await post<{ ok: boolean; message?: string }>('/api/settings/email-accounts/test', body)
      setNotice(result.message || tr('IMAP과 SMTP 연결에 성공했습니다.', 'IMAP and SMTP connections succeeded.', english))
    } catch (cause) {
      setError((cause as Error).message)
    } finally {
      setBusy('')
    }
  }

  const save = async () => {
    if (busy) return
    if (!email.trim() || (!editingId && !password)) {
      setError(tr('이메일 주소와 앱 비밀번호를 입력하세요.', 'Enter the email address and app password.', english))
      return
    }
    setBusy('save')
    setError('')
    setNotice('')
    try {
      const body: Record<string, unknown> = {provider, email: email.trim()}
      if (editingId) body.id = editingId
      if (password) body.password = password
      await post('/api/settings/email-accounts', body)
      await accounts.reload()
      onChanged?.()
      reset()
      setNotice(tr('이메일 계정을 저장했습니다. 앱 비밀번호는 금고에 암호화되어 다시 표시하지 않습니다.', 'Saved the mailbox. The app password is encrypted in the vault and never shown again.', english))
    } catch (cause) {
      setError((cause as Error).message)
    } finally {
      setBusy('')
    }
  }

  const remove = async (account: EmailAccount) => {
    if (busy) return
    if (!window.confirm(tr(
      `${account.email} 연결을 삭제하시겠습니까?`,
      `Remove the connection for ${account.email}?`,
      english,
    ))) return
    setBusy('delete')
    setError('')
    setNotice('')
    try {
      await del('/api/settings/email-accounts/' + encodeURIComponent(account.id))
      if (editingId === account.id) reset()
      await accounts.reload()
      onChanged?.()
      setNotice(tr('이메일 계정을 삭제했습니다.', 'Removed the email account.', english))
    } catch (cause) {
      setError((cause as Error).message)
    } finally {
      setBusy('')
    }
  }

  const hint = providerHints[provider] || providerHints.gmail
  return <Panel className="min-w-0 p-5">
    <Subheading title={tr('이메일 연결 (IMAP/SMTP)', 'Email connections (IMAP/SMTP)', english)} extra={<Mail size={19}/>} />
    <p className="mt-1 text-ui-tiny leading-5 text-muted">
      {tr(
        'Gmail·네이버·Outlook 계정으로 메일 검색·읽기·초안 작성을 하고, 실제 발송은 주인 확인을 거친 승인 후에만 합니다. 앱 비밀번호는 금고에 암호화해 저장합니다.',
        'Search, read and draft mail through Gmail, Naver or Outlook. Sending always waits for owner approval. App passwords are sealed in the local vault.',
        english,
      )}
    </p>
    {error && <Notice message={error} />}
    {notice && <p role="status" className="mt-3 rounded-xl border border-feature-positive-border bg-feature-positive-surface px-3 py-2 text-ui-xs text-feature-positive">{notice}</p>}
    <div className="mt-4 grid gap-3">
      <FormField label={tr('메일 제공자', 'Mail provider', english)}>
        <SelectInput value={provider} onChange={event => setProvider(event.target.value)}>
          <option value="gmail">Gmail</option>
          <option value="naver">{tr('네이버', 'Naver', english)}</option>
          <option value="outlook">Outlook</option>
        </SelectInput>
      </FormField>
      <p className="-mt-1 text-ui-tiny leading-5 text-muted">{english ? hint.en : hint.ko}</p>
      <FormField label={tr('이메일 주소', 'Email address', english)}>
        <TextInput type="email" value={email} onChange={event => setEmail(event.target.value)} placeholder="owner@gmail.com" autoComplete="off" />
      </FormField>
      <FormField label={tr('앱 비밀번호', 'App password', english)} hint={editingId ? tr('비워 두면 저장된 앱 비밀번호를 그대로 유지합니다.', 'Leave empty to keep the saved app password.', english) : undefined}>
        <TextInput type="password" value={password} onChange={event => setPassword(event.target.value)} placeholder={editingId ? tr('변경할 때만 입력', 'Enter only to replace', english) : ''} autoComplete="new-password" />
      </FormField>
      <div className="flex flex-wrap gap-2">
        <Button type="button" variant="secondary" disabled={Boolean(busy)} onClick={() => void test()}>
          <ShieldCheck size={15} /> {busy === 'test' ? tr('연결 확인 중…', 'Testing…', english) : tr('연결 테스트', 'Test connection', english)}
        </Button>
        <Button type="button" disabled={Boolean(busy)} onClick={() => void save()}>
          {editingId ? <Save size={15} /> : <Plus size={15} />} {editingId ? tr('수정 저장', 'Save changes', english) : tr('계정 추가', 'Add account', english)}
        </Button>
        {editingId && <Button type="button" variant="ghost" disabled={Boolean(busy)} onClick={reset}><X size={15} /> {tr('취소', 'Cancel', english)}</Button>}
      </div>
    </div>
    <div className="mt-5 border-t border-divider-soft pt-4">
      {accounts.value.length === 0
        ? <p className="text-ui-xs text-muted">{tr('연결된 이메일 계정이 없습니다.', 'No email accounts connected yet.', english)}</p>
        : <div className="grid gap-2">{accounts.value.map(account => <div key={account.id} className="flex flex-wrap items-center gap-2 rounded-xl border border-divider-soft bg-surface-soft px-3 py-2 text-ui-xs">
          <div className="min-w-0 flex-1">
            <strong className="block truncate">{account.providerLabel} · {account.email}</strong>
            <span className="text-muted">{account.imapHost}:{account.imapPort} · {account.smtpHost}:{account.smtpPort} · {tr('앱 비밀번호 저장됨', 'app password saved', english)}</span>
          </div>
          <Button type="button" variant="ghost" size="sm" disabled={Boolean(busy)} onClick={() => edit(account)}><Pencil size={13} /> {tr('수정', 'Edit', english)}</Button>
          <Button type="button" variant="ghost" size="sm" disabled={Boolean(busy)} onClick={() => void remove(account)}><Trash2 size={13} /> {tr('삭제', 'Delete', english)}</Button>
        </div>)}</div>}
    </div>
  </Panel>
}
