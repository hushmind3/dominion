import {useState} from 'react'
import {Mail, Globe2, X} from 'lucide-react'
import {Button} from './Primitives'
import {DialogBackdrop, DialogPanel} from './Dialog'
import {useLocale} from '../i18n'
import {EmailAccountsPanel} from '../pages/operations/EmailAccountsPanel'
import {SiteVaultPanel} from '../pages/operations/SiteVaultPanel'

/** One obvious dialog for the two personal credentials people look for in
 * Connections: mailbox IMAP/SMTP accounts and local site-login vault entries. */
export function PersonalConnectionsDialog({open, onClose}:{open:boolean; onClose:()=>void}) {
  const english = useLocale() === 'en'
  const [tab, setTab] = useState<'email'|'site'>('email')
  if (!open) return null
  return <DialogBackdrop onDismiss={onClose}><DialogPanel size="default">
    <div className="flex items-center justify-between border-b border-divider-soft p-4">
      <h2 className="text-ui-body font-bold">{english ? 'Email & site login connections' : '이메일·사이트 로그인 연결'}</h2>
      <Button size="icon" variant="ghost" aria-label={english ? 'Close' : '닫기'} onClick={onClose}><X size={16}/></Button>
    </div>
    <div className="max-h-[74vh] overflow-y-auto p-4">
      <div role="tablist" aria-label={english ? 'Personal connections' : '개인 연결 설정'} className="mb-4 flex flex-wrap gap-2 border-b border-divider pb-3">
        <button type="button" role="tab" aria-selected={tab==='email'} onClick={()=>setTab('email')}
          className={'inline-flex items-center gap-1.5 rounded-lg px-4 py-2 text-sm font-semibold '+(tab==='email'?'bg-brand-warm text-white':'bg-surface-active text-ink-muted hover:bg-divider-quiet')}>
          <Mail size={14}/>{english ? 'Email (IMAP/SMTP)' : '이메일 (IMAP/SMTP)'}
        </button>
        <button type="button" role="tab" aria-selected={tab==='site'} onClick={()=>setTab('site')}
          className={'inline-flex items-center gap-1.5 rounded-lg px-4 py-2 text-sm font-semibold '+(tab==='site'?'bg-brand-warm text-white':'bg-surface-active text-ink-muted hover:bg-divider-quiet')}>
          <Globe2 size={14}/>{english ? 'Site login vault' : '사이트 로그인 금고'}
        </button>
      </div>
      {tab==='email'?<EmailAccountsPanel/>:<SiteVaultPanel/>}
    </div>
  </DialogPanel></DialogBackdrop>
}
