import {useState} from 'react'
import {CalendarDays, Pencil, Play, Plus, RefreshCw, Save, Trash2, X} from 'lucide-react'
import {del, post} from '../../api'
import {Button, SelectInput, TextArea, TextInput} from '../../components/Primitives'
import {FormField, Notice, Panel, Subheading, useRemote} from '../../components/UI'
import {useLocale} from '../../i18n'

type CalendarEvent = {
  id: string
  title: string
  startsAt: string
  endsAt?: string | null
  allDay?: boolean
  location?: string
  notes?: string
  source?: string
}
type CalendarFeed = {id: string; name: string; eventCount?: number; lastSyncedAt?: string | null; lastError?: string | null}
type Automation = {
  id: string
  name: string
  prompt: string
  repeat: 'once' | 'daily' | 'weekdays'
  at?: string | null
  time?: string | null
  nextAt?: string | null
  enabled: boolean
  lastStatus?: string | null
  lastJobError?: string | null
  lastRunAt?: string | null
}

const tr = (ko: string, en: string, english: boolean) => (english ? en : ko)
const toLocalInput = (value?: string | null) => {
  if (!value) return ''
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return ''
  const local = new Date(date.getTime() - date.getTimezoneOffset() * 60_000)
  return local.toISOString().slice(0, 16)
}
const formatWhen = (value?: string | null) => {
  if (!value) return ''
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString()
}

/** Local calendar events plus optional ICS subscription feeds. Feed URLs are
 * write-only secrets stored in Vault and never returned to the browser. */
export function CalendarPanel() {
  const english = useLocale() === 'en'
  const events = useRemote<CalendarEvent[]>('/api/assistant/events', [])
  const feeds = useRemote<CalendarFeed[]>('/api/assistant/feeds', [])
  const [editingId, setEditingId] = useState('')
  const [title, setTitle] = useState('')
  const [startsAt, setStartsAt] = useState('')
  const [endsAt, setEndsAt] = useState('')
  const [location, setLocation] = useState('')
  const [notes, setNotes] = useState('')
  const [feedName, setFeedName] = useState('')
  const [feedUrl, setFeedUrl] = useState('')
  const [busy, setBusy] = useState('')
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')

  const resetEvent = () => {
    setEditingId('')
    setTitle('')
    setStartsAt('')
    setEndsAt('')
    setLocation('')
    setNotes('')
  }
  const editEvent = (event: CalendarEvent) => {
    setEditingId(event.id)
    setTitle(event.title)
    setStartsAt(toLocalInput(event.startsAt))
    setEndsAt(toLocalInput(event.endsAt))
    setLocation(event.location || '')
    setNotes(event.notes || '')
    setError('')
    setNotice('')
  }
  const saveEvent = async () => {
    if (busy) return
    if (!title.trim() || !startsAt) {
      setError(tr('일정 제목과 시작 시간을 입력하세요.', 'Enter a title and start time.', english))
      return
    }
    setBusy('event')
    setError('')
    setNotice('')
    try {
      await post('/api/assistant/events', {
        ...(editingId ? {id: editingId} : {}),
        title: title.trim(),
        startsAt,
        endsAt: endsAt || undefined,
        location: location.trim(),
        notes: notes.trim(),
      })
      await events.reload()
      resetEvent()
      setNotice(tr('일정을 저장했습니다.', 'Saved the event.', english))
    } catch (cause) {
      setError((cause as Error).message)
    } finally {
      setBusy('')
    }
  }
  const removeEvent = async (event: CalendarEvent) => {
    if (busy || event.source === 'ics') return
    if (!window.confirm(tr(`'${event.title}' 일정을 삭제할까요?`, `Delete '${event.title}'?`, english))) return
    setBusy('delete')
    setError('')
    try {
      await del('/api/assistant/events/' + encodeURIComponent(event.id))
      if (editingId === event.id) resetEvent()
      await events.reload()
    } catch (cause) {
      setError((cause as Error).message)
    } finally {
      setBusy('')
    }
  }
  const addFeed = async () => {
    if (busy || !feedName.trim() || !feedUrl.trim()) return
    setBusy('feed')
    setError('')
    setNotice('')
    try {
      const result = await post<{ok: boolean; feed: CalendarFeed}>('/api/assistant/feeds', {name: feedName.trim(), url: feedUrl.trim()})
      setFeedName('')
      setFeedUrl('')
      await feeds.reload()
      setNotice(tr('캘린더 주소를 저장했습니다. 구독을 동기화하려면 동기화를 누르세요.', 'Saved the calendar URL. Press sync to import events.', english))
      if (result.feed?.id) {
        try {
          const synced = await post<{imported: number}>(`/api/assistant/feeds/${encodeURIComponent(result.feed.id)}/sync`, {})
          await Promise.all([events.reload(), feeds.reload()])
          setNotice(tr(`${synced.imported}개 일정을 가져왔습니다.`, `Imported ${synced.imported} events.`, english))
        } catch (cause) {
          await feeds.reload()
          setError((cause as Error).message)
        }
      }
    } catch (cause) {
      setError((cause as Error).message)
    } finally {
      setBusy('')
    }
  }
  const syncFeed = async (feed: CalendarFeed) => {
    if (busy) return
    setBusy('sync')
    setError('')
    setNotice('')
    try {
      const synced = await post<{imported: number}>(`/api/assistant/feeds/${encodeURIComponent(feed.id)}/sync`, {})
      await Promise.all([events.reload(), feeds.reload()])
      setNotice(tr(`${feed.name}: ${synced.imported}개 일정을 가져왔습니다.`, `${feed.name}: imported ${synced.imported} events.`, english))
    } catch (cause) {
      await feeds.reload()
      setError((cause as Error).message)
    } finally {
      setBusy('')
    }
  }
  const removeFeed = async (feed: CalendarFeed) => {
    if (busy) return
    if (!window.confirm(tr(`'${feed.name}' 구독을 삭제할까요?`, `Remove the '${feed.name}' subscription?`, english))) return
    setBusy('delete')
    setError('')
    try {
      await del('/api/assistant/feeds/' + encodeURIComponent(feed.id))
      await Promise.all([events.reload(), feeds.reload()])
    } catch (cause) {
      setError((cause as Error).message)
    } finally {
      setBusy('')
    }
  }

  return <div className="grid gap-4">
    <Panel className="min-w-0 p-5">
      <Subheading title={tr('캘린더 일정', 'Calendar events', english)} extra={<CalendarDays size={19}/>} />
      <p className="mt-1 text-ui-tiny leading-5 text-muted">
        {tr('일정을 직접 추가하거나 Google 캘린더 등의 비공개 iCal(.ics) 주소를 연결해 가져올 수 있습니다. 캘린더 주소는 암호화해 저장합니다.',
          'Add events directly or subscribe to a private iCal (.ics) URL from Google Calendar. Subscription URLs are stored encrypted.', english)}
      </p>
      {error && <Notice message={error} />}
      {notice && <p role="status" className="mt-3 rounded-xl border border-feature-positive-border bg-feature-positive-surface px-3 py-2 text-ui-xs text-feature-positive">{notice}</p>}
      <div className="mt-4 grid gap-3">
        <FormField label={tr('일정 제목', 'Event title', english)}>
          <TextInput value={title} onChange={event => setTitle(event.target.value)} placeholder={tr('예: 치과 예약', 'e.g. Dentist appointment', english)} />
        </FormField>
        <div className="grid gap-3 sm:grid-cols-2">
          <FormField label={tr('시작', 'Starts', english)}>
            <TextInput type="datetime-local" value={startsAt} onChange={event => setStartsAt(event.target.value)} />
          </FormField>
          <FormField label={tr('종료 (선택)', 'Ends (optional)', english)}>
            <TextInput type="datetime-local" value={endsAt} onChange={event => setEndsAt(event.target.value)} />
          </FormField>
        </div>
        <FormField label={tr('장소 (선택)', 'Location (optional)', english)}>
          <TextInput value={location} onChange={event => setLocation(event.target.value)} />
        </FormField>
        <FormField label={tr('메모 (선택)', 'Notes (optional)', english)}>
          <TextArea rows={2} value={notes} onChange={event => setNotes(event.target.value)} />
        </FormField>
        <div className="flex flex-wrap gap-2">
          <Button type="button" disabled={Boolean(busy)} onClick={() => void saveEvent()}>
            {editingId ? <Save size={15}/> : <Plus size={15}/>} {editingId ? tr('수정 저장', 'Save changes', english) : tr('일정 추가', 'Add event', english)}
          </Button>
          {editingId && <Button type="button" variant="ghost" disabled={Boolean(busy)} onClick={resetEvent}><X size={15}/> {tr('취소', 'Cancel', english)}</Button>}
        </div>
      </div>
      <div className="mt-4 border-t border-divider-soft pt-3">
        {events.value.length === 0
          ? <p className="text-ui-xs text-muted">{tr('저장된 일정이 없습니다.', 'No events yet.', english)}</p>
          : <div className="grid max-h-64 gap-2 overflow-auto">{events.value.map(event => <div key={event.id} className="flex flex-wrap items-center gap-2 rounded-xl border border-divider-soft bg-surface-soft px-3 py-2 text-ui-xs">
            <div className="min-w-0 flex-1">
              <strong className="block truncate">{event.title}</strong>
              <span className="text-muted">{formatWhen(event.startsAt)}{event.location ? ' · ' + event.location : ''}{event.source === 'ics' ? ' · ' + tr('구독', 'subscribed', english) : ''}</span>
            </div>
            {event.source !== 'ics' && <Button type="button" variant="ghost" size="sm" disabled={Boolean(busy)} onClick={() => editEvent(event)}><Pencil size={13}/></Button>}
            {event.source !== 'ics' && <Button type="button" variant="ghost" size="sm" disabled={Boolean(busy)} onClick={() => void removeEvent(event)}><Trash2 size={13}/></Button>}
          </div>)}</div>}
      </div>
    </Panel>
    <Panel className="min-w-0 p-5">
      <Subheading title={tr('캘린더 구독 (.ics)', 'Calendar subscriptions (.ics)', english)} extra={<RefreshCw size={18}/>} />
      <div className="mt-3 grid gap-3 sm:grid-cols-2">
        <FormField label={tr('이름', 'Name', english)}><TextInput value={feedName} onChange={event => setFeedName(event.target.value)} placeholder={tr('내 캘린더', 'My calendar', english)} /></FormField>
        <FormField label={tr('비공개 iCal 주소', 'Private iCal URL', english)}><TextInput type="password" value={feedUrl} onChange={event => setFeedUrl(event.target.value)} placeholder="https://calendar.google.com/calendar/ical/.../basic.ics" autoComplete="new-password" /></FormField>
      </div>
      <Button type="button" className="mt-3" disabled={Boolean(busy) || !feedName.trim() || !feedUrl.trim()} onClick={() => void addFeed()}><Plus size={15}/> {tr('구독 추가', 'Add subscription', english)}</Button>
      <div className="mt-4 grid gap-2">
        {feeds.value.map(feed => <div key={feed.id} className="flex flex-wrap items-center gap-2 rounded-xl border border-divider-soft bg-surface-soft px-3 py-2 text-ui-xs">
          <div className="min-w-0 flex-1">
            <strong className="block truncate">{feed.name} · {feed.eventCount || 0}</strong>
            <span className="text-muted">{feed.lastSyncedAt ? tr('마지막 동기화 ', 'Synced ', english) + formatWhen(feed.lastSyncedAt) : tr('아직 동기화하지 않음', 'Not synced yet', english)}</span>
            {feed.lastError && <span className="block text-rose-600">{feed.lastError}</span>}
          </div>
          <Button type="button" variant="ghost" size="sm" disabled={Boolean(busy)} onClick={() => void syncFeed(feed)}><RefreshCw size={13}/> {tr('동기화', 'Sync', english)}</Button>
          <Button type="button" variant="ghost" size="sm" disabled={Boolean(busy)} onClick={() => void removeFeed(feed)}><Trash2 size={13}/></Button>
        </div>)}
      </div>
    </Panel>
  </div>
}

/** Recurring assistant tasks that run through the durable job queue. */
export function AutomationsPanel() {
  const english = useLocale() === 'en'
  const automations = useRemote<Automation[]>('/api/assistant/automations', [])
  const [editingId, setEditingId] = useState('')
  const [name, setName] = useState('')
  const [prompt, setPrompt] = useState('')
  const [repeat, setRepeat] = useState<'once' | 'daily' | 'weekdays'>('daily')
  const [at, setAt] = useState('')
  const [time, setTime] = useState('08:00')
  const [busy, setBusy] = useState('')
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')

  const reset = () => {
    setEditingId('')
    setName('')
    setPrompt('')
    setRepeat('daily')
    setAt('')
    setTime('08:00')
  }
  const edit = (item: Automation) => {
    setEditingId(item.id)
    setName(item.name)
    setPrompt(item.prompt)
    setRepeat(item.repeat)
    setAt(toLocalInput(item.at))
    setTime(item.time || '08:00')
    setError('')
    setNotice('')
  }
  const save = async () => {
    if (busy) return
    if (!name.trim() || !prompt.trim() || (repeat === 'once' ? !at : !time)) {
      setError(tr('이름, 지시문, 실행 시각을 입력하세요.', 'Enter a name, instruction and run time.', english))
      return
    }
    setBusy('save')
    setError('')
    setNotice('')
    try {
      await post('/api/assistant/automations', {
        ...(editingId ? {id: editingId} : {}),
        name: name.trim(),
        prompt: prompt.trim(),
        repeat,
        ...(repeat === 'once' ? {at} : {time}),
        enabled: true,
      })
      await automations.reload()
      reset()
      setNotice(tr('예약 작업을 저장했습니다. 정해진 시각에 비서가 실행합니다.', 'Saved. The assistant will run it at the scheduled time.', english))
    } catch (cause) {
      setError((cause as Error).message)
    } finally {
      setBusy('')
    }
  }
  const toggle = async (item: Automation) => {
    if (busy) return
    setBusy('toggle')
    setError('')
    try {
      await post('/api/assistant/automations', {id: item.id, enabled: !item.enabled})
      await automations.reload()
    } catch (cause) {
      setError((cause as Error).message)
    } finally {
      setBusy('')
    }
  }
  const runNow = async (item: Automation) => {
    if (busy) return
    setBusy('run')
    setError('')
    setNotice('')
    try {
      const result = await post<{jobId: string}>('/api/assistant/automations/' + encodeURIComponent(item.id) + '/run', {})
      await automations.reload()
      setNotice(tr(`지금 실행을 시작했습니다. 작업 ID: ${result.jobId}`, `Started now. Job ID: ${result.jobId}`, english))
    } catch (cause) {
      setError((cause as Error).message)
    } finally {
      setBusy('')
    }
  }
  const remove = async (item: Automation) => {
    if (busy) return
    if (!window.confirm(tr(`'${item.name}' 예약 작업을 삭제할까요?`, `Delete '${item.name}'?`, english))) return
    setBusy('delete')
    setError('')
    try {
      await del('/api/assistant/automations/' + encodeURIComponent(item.id))
      if (editingId === item.id) reset()
      await automations.reload()
    } catch (cause) {
      setError((cause as Error).message)
    } finally {
      setBusy('')
    }
  }

  return <Panel className="min-w-0 p-5">
    <Subheading title={tr('예약 작업 (비서 자동 실행)', 'Scheduled assistant tasks', english)} extra={<Play size={18}/>} />
    <p className="mt-1 text-ui-tiny leading-5 text-muted">
      {tr('정해진 시각에 비서가 스스로 실행합니다. 메일 발송·결제 같은 민감한 동작은 실행 시점에 승인을 다시 거칩니다.',
        'The assistant runs these at the scheduled time. Sensitive actions such as sending mail or payments still ask for approval when they run.', english)}
    </p>
    {error && <Notice message={error} />}
    {notice && <p role="status" className="mt-3 rounded-xl border border-feature-positive-border bg-feature-positive-surface px-3 py-2 text-ui-xs text-feature-positive">{notice}</p>}
    <div className="mt-4 grid gap-3">
      <FormField label={tr('예약 작업 이름', 'Task name', english)}>
        <TextInput value={name} onChange={event => setName(event.target.value)} placeholder={tr('예: 아침 브리핑', 'e.g. Morning briefing', english)} />
      </FormField>
      <FormField label={tr('실행할 지시', 'Instruction', english)} hint={tr('예: 오늘 일정과 새 메일을 요약해줘', "e.g. Summarize today's events and new mail", english)}>
        <TextArea rows={3} value={prompt} onChange={event => setPrompt(event.target.value)} />
      </FormField>
      <div className="grid gap-3 sm:grid-cols-2">
        <FormField label={tr('반복', 'Repeat', english)}>
          <SelectInput value={repeat} onChange={event => setRepeat(event.target.value as 'once' | 'daily' | 'weekdays')}>
            <option value="once">{tr('한 번', 'Once', english)}</option>
            <option value="daily">{tr('매일', 'Daily', english)}</option>
            <option value="weekdays">{tr('평일', 'Weekdays', english)}</option>
          </SelectInput>
        </FormField>
        {repeat === 'once'
          ? <FormField label={tr('실행 시각', 'Run at', english)}><TextInput type="datetime-local" value={at} onChange={event => setAt(event.target.value)} /></FormField>
          : <FormField label={tr('실행 시각 (HH:MM)', 'Run time (HH:MM)', english)}><TextInput type="time" value={time} onChange={event => setTime(event.target.value)} /></FormField>}
      </div>
      <div className="flex flex-wrap gap-2">
        <Button type="button" disabled={Boolean(busy)} onClick={() => void save()}>
          {editingId ? <Save size={15}/> : <Plus size={15}/>} {editingId ? tr('수정 저장', 'Save changes', english) : tr('예약 작업 추가', 'Add task', english)}
        </Button>
        {editingId && <Button type="button" variant="ghost" disabled={Boolean(busy)} onClick={reset}><X size={15}/> {tr('취소', 'Cancel', english)}</Button>}
      </div>
    </div>
    <div className="mt-4 border-t border-divider-soft pt-3">
      {automations.value.length === 0
        ? <p className="text-ui-xs text-muted">{tr('저장된 예약 작업이 없습니다.', 'No scheduled tasks yet.', english)}</p>
        : <div className="grid gap-2">{automations.value.map(item => <div key={item.id} className="flex flex-wrap items-center gap-2 rounded-xl border border-divider-soft bg-surface-soft px-3 py-2 text-ui-xs">
          <div className="min-w-0 flex-1">
            <strong className="block truncate">{item.name} <span className="font-normal text-muted">· {item.enabled ? tr('켜짐', 'on', english) : tr('꺼짐', 'off', english)}</span></strong>
            <span className="text-muted">{item.repeat === 'once' ? tr('한 번', 'once', english) : item.repeat === 'daily' ? tr('매일', 'daily', english) : tr('평일', 'weekdays', english)} {item.time || ''} · {tr('다음', 'next', english)} {formatWhen(item.nextAt)}</span>
            {item.lastStatus && <span className="block text-muted">{tr('최근 실행', 'Last run', english)}: {item.lastStatus}{item.lastJobError ? ' · ' + item.lastJobError : ''}</span>}
          </div>
          <Button type="button" variant="ghost" size="sm" disabled={Boolean(busy)} onClick={() => void toggle(item)}>{item.enabled ? tr('끄기', 'Off', english) : tr('켜기', 'On', english)}</Button>
          <Button type="button" variant="ghost" size="sm" disabled={Boolean(busy)} onClick={() => void runNow(item)}><Play size={13}/></Button>
          <Button type="button" variant="ghost" size="sm" disabled={Boolean(busy)} onClick={() => edit(item)}><Pencil size={13}/></Button>
          <Button type="button" variant="ghost" size="sm" disabled={Boolean(busy)} onClick={() => void remove(item)}><Trash2 size={13}/></Button>
        </div>)}</div>}
    </div>
  </Panel>
}

export function AssistantOverview({onOpen}:{onOpen:(tab:'email'|'site'|'calendar'|'automations')=>void}) {
  const english = useLocale() === 'en'
  const today = useRemote<{
    counts: {emails: number; siteLogins: number; calendarFeeds: number; automations: number}
    upcomingEvents: CalendarEvent[]
    nextAutomations: Automation[]
  }>('/api/assistant/today', {counts: {emails: 0, siteLogins: 0, calendarFeeds: 0, automations: 0}, upcomingEvents: [], nextAutomations: []})
  const counts = today.value.counts
  return <div className="grid gap-4">
    {today.error && <Notice message={today.error} />}
    <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
      {([
        ['emails', tr('연결된 메일', 'Mailboxes', english), counts.emails, 'email' as const],
        ['siteLogins', tr('사이트 로그인', 'Site logins', english), counts.siteLogins, 'site' as const],
        ['calendarFeeds', tr('캘린더 구독', 'Calendar feeds', english), counts.calendarFeeds, 'calendar' as const],
        ['automations', tr('예약 작업', 'Scheduled tasks', english), counts.automations, 'automations' as const],
      ] as const).map(([key, label, value, tab]) => <button type="button" key={key} onClick={() => onOpen(tab)} className="rounded-xl border border-divider bg-white p-3 text-left hover:bg-surface-soft">
        <small className="block text-ui-tiny text-muted">{label}</small>
        <strong className="block text-lg font-bold text-ink">{value}</strong>
      </button>)}
    </div>
    <Panel className="min-w-0 p-4">
      <Subheading title={tr('다가오는 일정 (24시간)', 'Upcoming events (24h)', english)} />
      {today.value.upcomingEvents.length === 0
        ? <p className="mt-2 text-ui-xs text-muted">{tr('예정된 일정이 없습니다.', 'No upcoming events.', english)}</p>
        : <div className="mt-2 grid gap-1 text-ui-xs">{today.value.upcomingEvents.map(event => <div key={event.id} className="flex justify-between gap-2"><strong className="truncate">{event.title}</strong><span className="shrink-0 text-muted">{formatWhen(event.startsAt)}</span></div>)}</div>}
    </Panel>
    <Panel className="min-w-0 p-4">
      <Subheading title={tr('다음 예약 작업', 'Next scheduled tasks', english)} />
      {today.value.nextAutomations.length === 0
        ? <p className="mt-2 text-ui-xs text-muted">{tr('예약된 작업이 없습니다.', 'No scheduled tasks.', english)}</p>
        : <div className="mt-2 grid gap-1 text-ui-xs">{today.value.nextAutomations.map(item => <div key={item.id} className="flex justify-between gap-2"><strong className="truncate">{item.name}</strong><span className="shrink-0 text-muted">{formatWhen(item.nextAt)}</span></div>)}</div>}
    </Panel>
    <p className="text-ui-tiny leading-5 text-muted">{tr('비밀번호와 앱 비밀번호는 금고에 암호화해 보관하며 이 화면에 다시 표시하지 않습니다.', 'Passwords and app passwords stay encrypted in the vault and are never shown again on this screen.', english)}</p>
  </div>
}
