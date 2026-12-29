import {useState} from 'react'
import {CalendarDays, Globe2, LayoutDashboard, Mail, Play, X} from 'lucide-react'
import {Button} from './Primitives'
import {DialogBackdrop, DialogPanel} from './Dialog'
import {useLocale} from '../i18n'
import {EmailAccountsPanel} from '../pages/operations/EmailAccountsPanel'
import {SiteVaultPanel} from '../pages/operations/SiteVaultPanel'
import {AssistantOverview, AutomationsPanel, CalendarPanel} from '../pages/operations/AssistantPanels'

type Tab = 'overview' | 'email' | 'site' | 'calendar' | 'automations'

/** One obvious dialog for the assistant's personal connections: overview,
 * mailbox IMAP/SMTP accounts, site-login vault, calendar and scheduled tasks. */
export function PersonalConnectionsDialog({open, onClose}:{open:boolean; onClose:()=>void}) {
  const english = useLocale() === 'en'
  const [tab, setTab] = useState<Tab>('overview')
  if (!open) return null
  const tabs: {id: Tab; label: string; icon: typeof Mail}[] = [
    {id: 'overview', label: english ? 'Overview' : '요약', icon: LayoutDashboard},
    {id: 'email', label: english ? 'Email' : '이메일', icon: Mail},
    {id: 'site', label: english ? 'Site logins' : '사이트 로그인', icon: Globe2},
    {id: 'calendar', label: english ? 'Calendar' : '캘린더', icon: CalendarDays},
    {id: 'automations', label: english ? 'Scheduled tasks' : '예약 작업', icon: Play},
  ]
  return <DialogBackdrop onDismiss={onClose}><DialogPanel size="default">
    <div className="flex items-center justify-between border-b border-divider-soft p-4">
      <h2 className="text-ui-body font-bold">{english ? 'Personal assistant connections' : '개인 비서 연결'}</h2>
      <Button size="icon" variant="ghost" aria-label={english ? 'Close' : '닫기'} onClick={onClose}><X size={16}/></Button>
    </div>
    <div className="max-h-[78vh] overflow-y-auto p-4">
      <div role="tablist" aria-label={english ? 'Personal assistant settings' : '개인 비서 설정'} className="mb-4 flex flex-wrap gap-2 border-b border-divider pb-3">
        {tabs.map(({id, label, icon: Icon}) => <button type="button" role="tab" key={id} aria-selected={tab === id} onClick={() => setTab(id)}
          className={'inline-flex items-center gap-1.5 rounded-lg px-3 py-2 text-sm font-semibold ' + (tab === id ? 'bg-brand-warm text-white' : 'bg-surface-active text-ink-muted hover:bg-divider-quiet')}>
          <Icon size={14}/>{label}
        </button>)}
      </div>
      {tab === 'overview' && <AssistantOverview onOpen={setTab}/>}
      {tab === 'email' && <EmailAccountsPanel/>}
      {tab === 'site' && <SiteVaultPanel/>}
      {tab === 'calendar' && <CalendarPanel/>}
      {tab === 'automations' && <AutomationsPanel/>}
    </div>
  </DialogPanel></DialogBackdrop>
}
