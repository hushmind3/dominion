import {useState} from 'react'
import {Globe2, Pencil, Plus, Save, Trash2, X} from 'lucide-react'
import {del, post} from '../../api'
import {Button, TextInput} from '../../components/Primitives'
import {FormField, Notice, Panel, Subheading, useRemote} from '../../components/UI'
import {useLocale} from '../../i18n'

type SiteLogin = {
  id: string
  site: string
  username: string
  hasPassword: boolean
  hasTotp: boolean
  createdAt?: string
  updatedAt?: string
}

const tr = (ko: string, en: string, english: boolean) => (english ? en : ko)

/** Local site-login vault editor. Plaintext passwords are write-only here:
 * existing secrets are never fetched back into the browser or shown. */
export function SiteVaultPanel() {
  const english = useLocale() === 'en'
  const logins = useRemote<SiteLogin[]>('/api/settings/site-logins', [])
  const [editingId, setEditingId] = useState('')
  const [site, setSite] = useState('')
  const [username, setUsername] = useState('')
  const [password, setPassword] = useState('')
  const [totpSecret, setTotpSecret] = useState('')
  const [removeTotp, setRemoveTotp] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')

  const reset = () => {
    setEditingId('')
    setSite('')
    setUsername('')
    setPassword('')
    setTotpSecret('')
    setRemoveTotp(false)
  }

  const edit = (login: SiteLogin) => {
    setEditingId(login.id)
    setSite(login.site)
    setUsername(login.username)
    setPassword('')
    setTotpSecret('')
    setRemoveTotp(false)
    setError('')
    setNotice('')
  }

  const save = async () => {
    if (busy) return
    if (!site.trim() || !username.trim()) {
      setError(tr('사이트 주소와 아이디를 입력하세요.', 'Enter the site and username.', english))
      return
    }
    if (!editingId && !password) {
      setError(tr('비밀번호를 입력하세요.', 'Enter the password.', english))
      return
    }
    setBusy(true)
    setError('')
    setNotice('')
    try {
      const body: Record<string, unknown> = {
        site: site.trim(),
        username: username.trim(),
      }
      if (editingId) body.id = editingId
      if (password) body.password = password
      if (totpSecret.trim()) body.totpSecret = totpSecret.trim()
      if (editingId && removeTotp) body.removeTotp = true
      await post('/api/settings/site-logins', body)
      await logins.reload()
      reset()
      setNotice(tr(
        '사이트 로그인을 암호화해 저장했습니다. 비밀번호는 다시 표시하지 않습니다.',
        'Saved the encrypted site login. The password is never shown again.',
        english,
      ))
    } catch (cause) {
      setError((cause as Error).message)
    } finally {
      setBusy(false)
    }
  }

  const remove = async (login: SiteLogin) => {
    if (busy) return
    if (!window.confirm(tr(
      `${login.site} 로그인 정보를 삭제하시겠습니까?`,
      `Delete the saved login for ${login.site}?`,
      english,
    ))) return
    setBusy(true)
    setError('')
    setNotice('')
    try {
      await del('/api/settings/site-logins/' + encodeURIComponent(login.id))
      if (editingId === login.id) reset()
      await logins.reload()
      setNotice(tr('사이트 로그인을 삭제했습니다.', 'Deleted the saved site login.', english))
    } catch (cause) {
      setError((cause as Error).message)
    } finally {
      setBusy(false)
    }
  }

  return <Panel className="min-w-0 p-5">
    <Subheading title={tr('사이트 로그인 금고', 'Site login vault', english)} extra={<Globe2 size={19}/>} />
    <p className="mt-1 text-ui-tiny leading-5 text-muted">
      {tr(
        '비밀번호와 TOTP 비밀키는 금고에 암호화해 저장합니다. 브라우저의 fill_secret 도구는 같은 사이트에서만 비밀번호나 현재 6자리 코드를 입력하며, 값은 화면·모델·로그에 다시 나타나지 않습니다. 제출 버튼은 별도로 누릅니다.',
        'Passwords and TOTP secrets are encrypted in the vault. The browser fill_secret tool only fills a password or current 6-digit code on the matching site, and never returns the secret in results, model context or logs. Submitting stays a separate step.',
        english,
      )}
    </p>
    {error && <Notice message={error} />}
    {notice && <p role="status" className="mt-3 rounded-xl border border-feature-positive-border bg-feature-positive-surface px-3 py-2 text-ui-xs text-feature-positive">{notice}</p>}
    <div className="mt-4 grid gap-3">
      <FormField label={tr('사이트 주소', 'Site address', english)} hint={tr('예: https://example.com 또는 example.com', 'e.g. https://example.com or example.com', english)}>
        <TextInput value={site} onChange={event => setSite(event.target.value)} placeholder="https://example.com" autoComplete="off" />
      </FormField>
      <FormField label={tr('아이디', 'Username', english)}>
        <TextInput value={username} onChange={event => setUsername(event.target.value)} placeholder="owner@example.com" autoComplete="off" />
      </FormField>
      <FormField label={tr('비밀번호', 'Password', english)} hint={editingId ? tr('비워 두면 저장된 비밀번호를 그대로 유지합니다.', 'Leave empty to keep the saved password.', english) : undefined}>
        <TextInput type="password" value={password} onChange={event => setPassword(event.target.value)} placeholder={editingId ? tr('변경할 때만 입력', 'Enter only to replace', english) : ''} autoComplete="new-password" />
      </FormField>
      <FormField label={tr('TOTP 비밀키 (선택)', 'TOTP secret (optional)', english)} hint={tr('인증 앱의 Base32 비밀키를 넣으면 마지막 6자리 코드를 계산해 입력합니다.', 'A Base32 authenticator secret lets fill_secret calculate the current 6-digit code.', english)}>
        <TextInput type="password" value={totpSecret} onChange={event => setTotpSecret(event.target.value)} placeholder={editingId ? tr('변경할 때만 입력', 'Enter only to replace', english) : 'JBSWY3DPEHPK3PXP'} autoComplete="new-password" />
      </FormField>
      {editingId && <label className="flex items-center gap-2 text-ui-xs">
        <TextInput type="checkbox" checked={removeTotp} onChange={event => setRemoveTotp(event.target.checked)} />
        {tr('저장된 TOTP 비밀키 삭제', 'Remove saved TOTP secret', english)}
      </label>}
      <div className="flex flex-wrap gap-2">
        <Button type="button" disabled={busy} onClick={() => void save()}>
          {editingId ? <Save size={15} /> : <Plus size={15} />} {editingId ? tr('수정 저장', 'Save changes', english) : tr('로그인 추가', 'Add login', english)}
        </Button>
        {editingId && <Button type="button" variant="ghost" disabled={busy} onClick={reset}><X size={15} /> {tr('취소', 'Cancel', english)}</Button>}
      </div>
    </div>
    <div className="mt-5 border-t border-divider-soft pt-4">
      {logins.value.length === 0
        ? <p className="text-ui-xs text-muted">{tr('저장된 사이트 로그인이 없습니다.', 'No saved site logins yet.', english)}</p>
        : <div className="grid gap-2">{logins.value.map(login => <div key={login.id} className="flex flex-wrap items-center gap-2 rounded-xl border border-divider-soft bg-surface-soft px-3 py-2 text-ui-xs">
          <div className="min-w-0 flex-1">
            <strong className="block truncate">{login.site}</strong>
            <span className="text-muted">{login.username} · {tr('비밀번호 저장됨', 'password saved', english)}{login.hasTotp ? ' · TOTP' : ''}</span>
          </div>
          <Button type="button" variant="ghost" size="sm" disabled={busy} onClick={() => edit(login)}><Pencil size={13} /> {tr('수정', 'Edit', english)}</Button>
          <Button type="button" variant="ghost" size="sm" disabled={busy} onClick={() => void remove(login)}><Trash2 size={13} /> {tr('삭제', 'Delete', english)}</Button>
        </div>)}</div>}
    </div>
  </Panel>
}
