import {useEffect, useRef, useState} from 'react'
import {Archive, Check, KeyRound, RefreshCw, RotateCcw, ShieldAlert, TriangleAlert} from 'lucide-react'
import {post} from '../../api'
import {piWebEnabled} from '../../pi-web'
import {Button, TextInput} from '../../components/Primitives'
import {Action, Notice, Panel, StateTag, Subheading, useRemote} from '../../components/UI'
import {formatDateTime, t} from '../../i18n'
type Backup = {name: string; path: string; bytes: number; encrypted: boolean; attachmentsIncluded?: boolean; modifiedAt?: string; scope?:string; piFileCount?:number}
type KeyStatus = {activeVersion?: number; versions?: number[]; error?: string}
type SecretStatus = {previousKeys?: number; oldKeyFiles?: string[]; error?: string}
type MaintenanceState = {maintenance: boolean}

function formatBytes(bytes?: number) {
  if (!bytes) return '0 B'
  const units = ['B', 'KB', 'MB', 'GB']
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit += 1
  }
  return `${value.toFixed(unit === 0 ? 0 : 1)} ${units[unit]}`
}

export function BackupPanel() {
  const backups = useRemote<Backup[]>('/api/system/backups', [])
  const backupKeys = useRemote<KeyStatus>('/api/system/backup-keys', {})
  const secretKey = useRemote<SecretStatus>('/api/system/secret-key', {})
  const maintenance = useRemote<MaintenanceState>('/api/system/maintenance', {maintenance: false})
  const [busy, setBusy] = useState('')
  const busyRef = useRef(false)
  const [error, setError] = useState('')
  const [message, setMessage] = useState('')
  const [attachmentWarning,setAttachmentWarning] = useState('')
  const [remoteWarning,setRemoteWarning] = useState('')
  const [selected, setSelected] = useState('')
  const [confirmedSnapshot, setConfirmedSnapshot] = useState('')
  const [keepOld, setKeepOld] = useState(false)
  const [includePi, setIncludePi] = useState(true)
  const active = maintenance.value.maintenance
  const maintenanceKnown = !maintenance.loading && !maintenance.error
  const backupKeyKnown = !backupKeys.loading && !backupKeys.error
  const secretKeyKnown = !secretKey.loading && !secretKey.error
  const selectedBackup = !backups.loading && !backups.error
    ? backups.value.find(backup => backup.name === selected && backup.encrypted)
    : undefined
  const snapshotIdentity = selectedBackup
    ? JSON.stringify([selectedBackup.name, selectedBackup.path, selectedBackup.bytes, selectedBackup.modifiedAt])
    : ''
  const canConfirm = maintenanceKnown && active && Boolean(snapshotIdentity)
  const confirm = canConfirm && confirmedSnapshot === snapshotIdentity

  useEffect(() => {
    setConfirmedSnapshot('')
  }, [snapshotIdentity, maintenanceKnown, active])

  const reload = async () => {
    await Promise.all([backups.reload(), backupKeys.reload(), secretKey.reload(), maintenance.reload()])
  }

  const run = async (name: string, task: () => Promise<void>) => {
    if (busyRef.current) return
    busyRef.current = true
    setBusy(name)
    setError('')
    setMessage('')
    try {
      await task()
    } catch (cause) {
      setError((cause as Error).message)
    } finally {
      busyRef.current = false
      setBusy('')
    }
  }

  const createBackup = () => run('create', async () => {
    setAttachmentWarning('')
    setRemoteWarning('')
    const result = await post<{ok: boolean; bytes: number; path: string; attachmentsIncluded?:boolean; currentAttachmentCount?:number; nativeSessionsIncluded?:boolean; piFileCount?:number; remote?: {attempted?: boolean; uploaded?: boolean; verified?: boolean; error?: string}}>('/api/system/backup', {includePi:piWebEnabled&&includePi})
    await reload()
    if(result.attachmentsIncluded===false && (result.currentAttachmentCount??0)>0){
      setAttachmentWarning(t('ops.backup.attachmentsCurrentCount',{count:result.currentAttachmentCount??0}))
    }
    const remote = result.remote
    const remoteVerified = remote?.attempted && remote.uploaded && remote.verified
    setMessage(remoteVerified
      ? t('ops.backup.createdRemote', {size: formatBytes(result.bytes), state: t('ops.backup.remoteVerified')})
      : t('ops.backup.created', {size: formatBytes(result.bytes)})+(result.nativeSessionsIncluded?' · Pi 프로필 파일 '+result.piFileCount+'개 포함 (OAuth auth.json 제외)':''))
    if (remote?.attempted && !remoteVerified) {
      setRemoteWarning(t(remote.uploaded ? 'ops.backup.remoteUnverified' : 'ops.backup.remoteFailed'))
    }
  })

  const toggleMaintenance = () => run('maintenance', async () => {
    const next = !active
    setConfirmedSnapshot('')
    await post('/api/system/maintenance', {enabled: next})
    await reload()
    setMessage(next ? t('ops.backup.maintenanceOn') : t('ops.backup.maintenanceOff'))
  })

  const restore = () => run('restore', async () => {
    if (!canConfirm || !selectedBackup || !confirm) return
    setConfirmedSnapshot('')
    const result=await post<{path?:string;liveReplaced?:boolean}>('/api/system/restore', {path: selectedBackup.name, confirm: true})
    if(piWebEnabled){setMessage('검증된 복원본을 별도 경로에 저장했습니다: '+result.path+' · 실행 중 DB·Pi 프로필은 변경하지 않았습니다.');return}
    setMessage(t('ops.backup.restored'))
    window.setTimeout(() => window.location.reload(), 1200)
  })

  const rotateBackupKeys = () => run('backupKeys', async () => {
    const result = await post<{activeVersion: number; retainedVersions: number[]; reencrypted: number}>('/api/system/backup-keys/rotate', {keepOld})
    await reload()
    setMessage(piWebEnabled?'새 백업 키 버전 '+result.activeVersion+' 활성화. 기존 키와 백업을 그대로 보존했습니다.':t('ops.backup.keysRotated', {version: result.activeVersion, count: result.reencrypted}))
  })

  const rotateSecretKey = () => run('secretKey', async () => {
    const result = await post<{secretsReencrypted: number; legacyBackupsMigrated: number}>('/api/system/secret-key/rotate', {keepOld})
    await reload()
    setMessage(t('ops.backup.secretRotated', {secrets: result.secretsReencrypted, backups: result.legacyBackupsMigrated}))
  })

  return <Panel className="min-w-0 p-5 xl:col-span-2">
    <Subheading title={t('ops.backup')} extra={<Archive size={19}/>}/>
    <p>{piWebEnabled?'DOMINION 제품 SQLite만 암호화 백업합니다. Pi 세션·설정·채널 키는 옵션으로 함께 암호화할 수 있습니다. OAuth auth.json과 백업 복호화 키는 별도로 보존해야 합니다. 복원은 별도 검증 사본을 생성하며 라이브 DB를 교체하지 않습니다.':t('ops.backup.desc')}</p>
    <Notice message={maintenance.error||backupKeys.error||secretKey.error||backups.error}/>
    <div className="mt-2 flex items-start gap-2 rounded-xl border border-[#EED9CC] bg-brand-wash p-3 text-[11px] leading-5 text-[#7C5A48]" role="note">
      <TriangleAlert size={15} className="mt-0.5 shrink-0"/>
      <span>{t('ops.backup.attachmentsIncluded')}</span>
    </div>
    {piWebEnabled&&<label className="mt-3 flex items-center gap-2 text-xs text-ink-strong"><TextInput type="checkbox" checked={includePi} disabled={Boolean(busy)} onChange={event=>setIncludePi(event.target.checked)}/> Pi 세션·설정·확장·Skills·채널 키까지 암호화 백업 (OAuth 계정 인증 제외)</label>}
    <div className="mt-3 flex flex-wrap items-center gap-2">
      <Action onClick={createBackup} disabled={Boolean(busy)}>
        {busy === 'create' ? <RefreshCw size={16} className="animate-spin"/> : <Archive size={16}/>} {busy === 'create' ? t('ops.backup.creating') : t('ops.backup.create')}
      </Action>
      {maintenanceKnown?<StateTag online={active}>{active ? t('ops.backup.maintenanceActive') : t('ops.backup.maintenanceInactive')}</StateTag>:<span role="status" className="text-[11px] text-ink-soft">{maintenance.loading?t('ops.loading'):t('ops.dataUnavailable')}</span>}
      <Button variant="secondary" onClick={toggleMaintenance} disabled={!maintenanceKnown||Boolean(busy)}>
        <ShieldAlert size={16}/> {active ? t('ops.backup.maintenanceStop') : t('ops.backup.maintenanceStart')}
      </Button>
      <Button variant="ghost" onClick={() => void reload()} disabled={Boolean(busy)}>
        <RefreshCw size={15}/> {t('ops.refresh')}
      </Button>
    </div>
    <div className="mt-4 grid gap-3 sm:grid-cols-2">
      <div className="rounded-xl border border-divider-soft bg-surface-soft p-3">
        <div className="flex items-center justify-between gap-2">
          <strong className="text-[12px] text-ink-strong">{t('ops.backup.keys')}</strong>
          <span className="text-[11px] text-ink-soft">{backupKeyKnown?t('ops.backup.activeVersion', {version: backupKeys.value.activeVersion ?? 1}):backupKeys.loading?t('ops.loading'):t('ops.dataUnavailable')}</span>
        </div>
        <p className="mt-1 text-[11px] leading-5 text-ink-soft">{backupKeyKnown?t('ops.backup.keys.desc', {count: backupKeys.value.versions?.length ?? 1}):backupKeys.loading?t('ops.loading'):t('ops.dataUnavailable')}</p>
        <Button variant="secondary" className="mt-2" onClick={rotateBackupKeys} disabled={!active||!maintenanceKnown||!backupKeyKnown||Boolean(busy)}>
          <KeyRound size={15}/> {busy === 'backupKeys' ? t('ops.backup.rotating') : t('ops.backup.rotateKeys')}
        </Button>
      </div>
      <div className="rounded-xl border border-divider-soft bg-surface-soft p-3">
        <div className="flex items-center justify-between gap-2">
          <strong className="text-[12px] text-ink-strong">{t('ops.backup.secret')}</strong>
          <span className="text-[11px] text-ink-soft">{secretKeyKnown?t('ops.backup.previousKeys', {count: secretKey.value.previousKeys ?? 0}):secretKey.loading?t('ops.loading'):t('ops.dataUnavailable')}</span>
        </div>
        <p className="mt-1 text-[11px] leading-5 text-ink-soft">{t('ops.backup.secret.desc')}</p>
        <Button variant="secondary" className="mt-2" onClick={rotateSecretKey} disabled={piWebEnabled||!active||!maintenanceKnown||!secretKeyKnown||Boolean(busy)}>
          <KeyRound size={15}/> {busy === 'secretKey' ? t('ops.backup.rotating') : t('ops.backup.rotateSecret')}
        </Button>
      </div>
    </div>
    <label className="mt-3 flex items-center gap-2 text-[11px] text-[#5C544A]">
      <TextInput type="checkbox" checked={keepOld} onChange={event => setKeepOld(event.target.checked)}/>
      {t('ops.backup.keepOld')}
    </label>
    {error && <Notice message={error}/>}
    {message && <div className="my-3 flex items-center gap-2 rounded-xl border border-emerald-200 bg-emerald-50 p-3 text-sm text-emerald-700"><Check size={16}/>{message}</div>}
    {attachmentWarning && <Notice message={attachmentWarning}/>}
    {remoteWarning && <div role="alert" className="my-3 flex items-start gap-2 rounded-xl border border-amber-200 bg-amber-50 p-3 text-sm text-amber-900"><TriangleAlert size={16} className="mt-0.5 shrink-0"/>{remoteWarning}</div>}
    <div className="mt-5 border-t border-divider-soft pt-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <strong className="text-[13px] text-ink-strong">{t('ops.backup.files')}</strong>
        <span className="text-[10px] font-bold uppercase tracking-widest text-ink-subtle">{backups.loading||backups.error?'—':backups.value.length} FILES</span>
      </div>
      {backups.loading?<p className="mt-2 text-[11px] text-ink-subtle">{t('ops.loading')}</p>:backups.error?<p role="status" className="mt-2 text-[11px] text-ink-subtle">{t('ops.dataUnavailable')}</p>:backups.value.length ? <div className="mt-2 grid gap-2">
        {backups.value.map(backup => <label key={backup.name} className={'flex min-w-0 flex-wrap items-center gap-3 rounded-xl border px-3 py-2 text-[11px] ' + (selected === backup.name ? 'border-[#C7B18F] bg-[#F2EADF]' : 'border-divider-soft bg-white')}>
          <TextInput type="radio" name="backup" disabled={!backup.encrypted || Boolean(busy)} checked={selected === backup.name} onChange={() => { setSelected(backup.name); setConfirmedSnapshot('') }}/>
          <span className="min-w-0 flex-1"><strong className="block break-all text-[11px] text-ink-strong">{backup.name}</strong><small className="text-[10px] text-ink-subtle">{formatBytes(backup.bytes)} · {backup.modifiedAt ? formatDateTime(backup.modifiedAt) : ''} · {backup.encrypted ? t('ops.backup.encrypted') : t('ops.backup.plain')} · {backup.attachmentsIncluded===true ? t('ops.backup.filesIncluded'):t('ops.backup.filesUnknown')} · {backup.scope==='product-and-pi'?'Pi 파일 '+(backup.piFileCount??0)+'개 포함':'제품 DB'}</small></span>
        </label>)}
      </div> : <p className="mt-2 text-[11px] text-ink-subtle">{t('ops.backup.noFiles')}</p>}
      <div className="mt-3 rounded-xl border border-[#EED9CC] bg-brand-wash p-3">
        <div className="flex items-start gap-2 text-[11px] leading-5 text-[#7C5A48]"><TriangleAlert size={15} className="mt-0.5 shrink-0"/><span>{t('ops.backup.restoreWarning')}</span></div>
        <label className="mt-2 flex items-center gap-2 text-[11px] text-[#5C544A]">
          <TextInput type="checkbox" checked={confirm} disabled={!canConfirm || Boolean(busy)} onChange={event => setConfirmedSnapshot(event.target.checked ? snapshotIdentity : '')}/>
          {t('ops.backup.restoreConfirm')}
        </label>
        <Button variant="danger" className="mt-2" disabled={!canConfirm || !confirm || Boolean(busy)} onClick={restore}>
          {busy === 'restore' ? <RefreshCw size={15} className="animate-spin"/> : <RotateCcw size={15}/>} {busy === 'restore' ? t('ops.backup.restoring') : t('ops.backup.restore')}
        </Button>
        {!active && <p className="mt-1 text-[10px] text-[#9A5B48]">{t('ops.backup.needMaintenance')}</p>}
      </div>
    </div>
  </Panel>
}
