import {useEffect,useRef,useState} from 'react'
import {Archive, KeyRound, RefreshCw, RotateCcw, ShieldAlert, TriangleAlert} from 'lucide-react'
import {post} from '../../api'
import {Button, TextInput} from '../../components/Primitives'
import {Action, Notice, Panel, StateTag, Subheading, useRemote,SuccessNotice} from '../../components/UI'
import {t} from '../../i18n'
import {tx} from '../../i18n/uiExtra'
type Backup = {name: string; path: string; bytes: number; encrypted: boolean; modifiedAt?: string}
type KeyStatus = {activeVersion?: number; versions?: number[]; error?: string}
type SecretStatus = {previousKeys?: number; oldKeyFiles?: string[]; error?: string}
type MaintenanceState = {maintenance: boolean}
type Destination = {offsiteDir?: string | null; remoteUrl?: string | null; tokenConnected?: boolean}

export function BackupPanel() {
  const backups = useRemote<Backup[]>('/api/system/backups', [])
  const backupKeys = useRemote<KeyStatus>('/api/system/backup-keys', {})
  const secretKey = useRemote<SecretStatus>('/api/system/secret-key', {})
  const maintenance = useRemote<MaintenanceState>('/api/system/maintenance', {maintenance: false})
  const destination = useRemote<Destination>('/api/system/backup-destination', {})
  const [folder, setFolder] = useState('')
  const [remoteUrl, setRemoteUrl] = useState('')
  const [token, setToken] = useState('')
  useEffect(() => {
    if (destination.value && destination.value.offsiteDir !== undefined) {
      setFolder(destination.value.offsiteDir ?? '')
      setRemoteUrl(destination.value.remoteUrl ?? '')
    }
  }, [destination.value])
  const [busy, setBusy] = useState('')
  const operationInFlight = useRef(false)
  const [error, setError] = useState('')
  const [message, setMessage] = useState('')
  const [selected, setSelected] = useState('')
  const [confirm, setConfirm] = useState(false)
  const [keepOld, setKeepOld] = useState(false)
  const active = maintenance.value.maintenance

  const reload = async () => {
    await Promise.all([backups.reload(), backupKeys.reload(), secretKey.reload(), maintenance.reload()])
  }

  const run = async (name: string, task: () => Promise<void>) => {
    // Ref takes the lock synchronously, before a second click can run with
    // a stale React render. Never double-submit restore or key rotation.
    if (operationInFlight.current) return
    operationInFlight.current = true
    setBusy(name)
    setError('')
    setMessage('')
    try {
      await task()
    } catch (cause) {
      setError((cause as Error).message)
    } finally {
      operationInFlight.current = false
      setBusy('')
    }
  }

  const createBackup = () => run('create', async () => {
    const result = await post<{ok: boolean; bytes: number; path: string; remote?: {attempted?: boolean; uploaded?: boolean; verified?: boolean; error?: string}}>('/api/system/backup', {})
    await reload()
    const remote = result.remote
    setMessage(
      remote?.attempted
        ? tx('stage35.backup.createdRemote', {
            state: remote.uploaded && remote.verified ? t('ops.backup.remoteVerified') : t('ops.backup.remotePending'),
          })
        : tx('stage35.backup.created'),
    )
  })

  const saveDestination = () => run('destination', async () => {
    await post('/api/system/backup-destination', {offsiteDir: folder, remoteUrl, token})
    setToken('')
    await destination.reload()
    setMessage(tx('stage38.backup.saved'))
  })

  const toggleMaintenance = () => run('maintenance', async () => {
    const next = !active
    await post('/api/system/maintenance', {enabled: next})
    await reload()
    setMessage(next ? t('ops.backup.maintenanceOn') : t('ops.backup.maintenanceOff'))
  })

  const restore = () => run('restore', async () => {
    if (!selected || !confirm) return
    await post('/api/system/restore', {path: selected, confirm: true})
    setMessage(t('ops.backup.restored'))
    window.setTimeout(() => window.location.reload(), 1200)
  })

  const rotateBackupKeys = () => run('backupKeys', async () => {
    const result = await post<{activeVersion: number; retainedVersions: number[]; reencrypted: number}>('/api/system/backup-keys/rotate', {keepOld})
    await reload()
    setMessage(t('ops.backup.keysRotated'))
  })

  const rotateSecretKey = () => run('secretKey', async () => {
    const result = await post<{secretsReencrypted: number; legacyBackupsMigrated: number}>('/api/system/secret-key/rotate', {keepOld})
    await reload()
    setMessage(t('ops.backup.secretRotated'))
  })

  return <Panel className="min-w-0 p-5 xl:col-span-2">
    <Subheading title={t('ops.backup')} extra={<Archive size={19}/>}/>
    <p>{t('ops.backup.desc')}</p>
    <div className="mt-3 flex flex-wrap items-center gap-2">
      <Action onClick={createBackup} disabled={Boolean(busy)}>
        {busy === 'create' ? <RefreshCw size={16} className="animate-spin"/> : <Archive size={16}/>} {busy === 'create' ? t('ops.backup.creating') : t('ops.backup.create')}
      </Action>
      <StateTag online={active}>{active ? t('ops.backup.maintenanceActive') : t('ops.backup.maintenanceInactive')}</StateTag>
      <Button variant="secondary" onClick={toggleMaintenance} disabled={Boolean(busy)}>
        <ShieldAlert size={16}/> {active ? t('ops.backup.maintenanceStop') : t('ops.backup.maintenanceStart')}
      </Button>
      <Button variant="ghost" onClick={() => void reload()} disabled={Boolean(busy)}>
        <RefreshCw size={15}/> {t('ops.refresh')}
      </Button>
    </div>
    <div className="mt-4 grid gap-3 sm:grid-cols-2">
      <div className="rounded-xl border border-divider-soft bg-surface-soft p-3">
        <div className="flex items-center justify-between gap-2">
          <strong className="text-ui-xs text-ink-soft">{t('ops.backup.keys')}</strong>
        </div>
        <p className="mt-1 text-ui-tiny leading-5 text-muted">{t('ops.backup.keys.desc')}</p>
        <Button variant="secondary" className="mt-2" onClick={rotateBackupKeys} disabled={!active || Boolean(busy)}>
          <KeyRound size={15}/> {busy === 'backupKeys' ? t('ops.backup.rotating') : t('ops.backup.rotateKeys')}
        </Button>
      </div>
      <div className="rounded-xl border border-divider-soft bg-surface-soft p-3">
        <div className="flex items-center justify-between gap-2">
          <strong className="text-ui-xs text-ink-soft">{t('ops.backup.secret')}</strong>
        </div>
        <p className="mt-1 text-ui-tiny leading-5 text-muted">{t('ops.backup.secret.desc')}</p>
        <Button variant="secondary" className="mt-2" onClick={rotateSecretKey} disabled={!active || Boolean(busy)}>
          <KeyRound size={15}/> {busy === 'secretKey' ? t('ops.backup.rotating') : t('ops.backup.rotateSecret')}
        </Button>
      </div>
    </div>
    <div className="mt-4 rounded-xl border border-divider-soft bg-surface-soft p-3">
      <div className="flex items-center justify-between gap-2">
        <strong className="text-ui-xs text-ink-soft">{tx('stage38.backup.destination')}</strong>
        <StateTag online={Boolean(folder || remoteUrl)}>{folder || remoteUrl ? tx('stage38.backup.connected') : tx('stage38.backup.notConnected')}</StateTag>
      </div>
      <p className="mt-1 text-ui-tiny leading-5 text-muted">{tx('stage38.backup.destinationDesc')}</p>
      <div className="mt-2 grid gap-2">
        <TextInput value={folder} onChange={event => setFolder(event.target.value)} placeholder={tx('stage38.backup.folder')} aria-label={tx('stage38.backup.folder')}/>
        <TextInput value={remoteUrl} onChange={event => setRemoteUrl(event.target.value)} placeholder={tx('stage38.backup.url')} aria-label={tx('stage38.backup.url')}/>
        <TextInput type="password" value={token} onChange={event => setToken(event.target.value)} placeholder={tx('stage38.backup.token')} aria-label={tx('stage38.backup.token')}/>
      </div>
      <Button variant="secondary" className="mt-2" onClick={saveDestination} disabled={Boolean(busy)}>
        {tx('stage38.backup.save')}
      </Button>
    </div>
    <label className="mt-3 flex items-center gap-2 text-ui-tiny text-ink-muted">
      <TextInput type="checkbox" checked={keepOld} onChange={event => setKeepOld(event.target.checked)}/>
      {t('ops.backup.keepOld')}
    </label>
    {error && <Notice message={error}/>}
    <SuccessNotice>{message}</SuccessNotice>
    <div className="mt-5 border-t border-divider-soft pt-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <strong className="text-ui-sm text-ink-soft">{t('ops.backup.files')}</strong>
      </div>
      {backups.value.length ? <div className="mt-2 grid gap-2">
        {backups.value.map(backup => <label key={backup.name} className={'flex min-w-0 flex-wrap items-center gap-3 rounded-xl border px-3 py-2 text-ui-tiny ' + (selected === backup.name ? 'border-muted-faint bg-divider-soft' : 'border-divider-soft bg-white')}>
          <TextInput type="radio" name="backup" disabled={!backup.encrypted} checked={selected === backup.name} onChange={() => { setSelected(backup.name); setConfirm(false) }}/>
          <span className="min-w-0 flex-1"><strong className="block break-all text-ui-tiny text-ink-soft">{backup.name}</strong><small className="text-ui-micro text-muted">{backup.encrypted ? t('ops.backup.encrypted') : t('ops.backup.plain')}</small></span>
        </label>)}
      </div> : <p className="mt-2 text-ui-tiny text-muted">{t('ops.backup.noFiles')}</p>}
      <div className="mt-3 rounded-xl border border-brand-wash bg-brand-subtle p-3">
        <div className="flex items-start gap-2 text-ui-tiny leading-5 text-ink-muted"><TriangleAlert size={15} className="mt-0.5 shrink-0"/><span>{t('ops.backup.restoreWarning')}</span></div>
        <label className="mt-2 flex items-center gap-2 text-ui-tiny text-ink-muted">
          <TextInput type="checkbox" checked={confirm} disabled={!selected || !active} onChange={event => setConfirm(event.target.checked)}/>
          {t('ops.backup.restoreConfirm')}
        </label>
        <Button variant="danger" className="mt-2" disabled={!active || !selected || !confirm || Boolean(busy)} onClick={restore}>
          {busy === 'restore' ? <RefreshCw size={15} className="animate-spin"/> : <RotateCcw size={15}/>} {busy === 'restore' ? t('ops.backup.restoring') : t('ops.backup.restore')}
        </Button>
        {!active && <p className="mt-1 text-ui-micro text-muted">{t('ops.backup.needMaintenance')}</p>}
      </div>
    </div>
  </Panel>
}
