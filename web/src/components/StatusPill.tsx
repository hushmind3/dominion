import type {ReactNode} from 'react'
import {t,useLocale,type LocaleKey} from '../i18n'

const labels:Record<string,LocaleKey>={queued:'st.queued',planning:'st.planning',running:'st.running',reviewing:'st.reviewing',repairing:'st.repairing',completed:'st.completed',failed:'st.failed',needs_review:'st.needs_review',budget_exceeded:'st.budget_exceeded',cancelled:'st.cancelled',pending:'st.pending',available:'st.available',ready:'st.ready',answered_unverified:'st.answered_unverified',answered_verified:'st.answered_verified',awaiting_approval:'st.awaiting_approval',exhausted:'st.exhausted',denied:'st.denied',interrupted:'st.interrupted',in_doubt:'st.in_doubt',owner_accepted:'st.owner_accepted',owner_rejected:'st.owner_rejected',observed:'st.observed',applied:'st.applied',verified:'st.verified',superseded:'st.superseded',created:'st.created',corrected:'st.corrected',archived:'st.archived',downloading:'st.downloading',paused:'st.paused',resolving:'st.resolving',verifying:'st.verifying',extracting:'st.extracting',installing:'st.installing',active:'st.active',enabled:'st.enabled',disabled:'st.disabled',idle:'st.idle',stopped:'st.stopped',unverified:'st.answered_unverified'}
export function StatusPill({status,children}:{status:string;children?:ReactNode}){
 useLocale()
 const tone=['completed','ready','available'].includes(status)?'bg-status-success-surface text-status-success ring-status-success/20':
  ['failed','budget_exceeded'].includes(status)?'bg-status-danger-surface text-status-danger ring-status-danger/20':
  ['needs_review','repairing'].includes(status)?'bg-status-warning-surface text-status-warning-ink ring-status-warning/30':
  ['running','reviewing','planning'].includes(status)?'bg-brand-subtle text-brand-hover ring-brand-wash':'bg-surface-warm text-ink-muted ring-divider-warm';
 return <span className={'inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-ui-tiny font-semibold ring-1 ring-inset '+tone}>
  {children??(labels[status]?t(labels[status]):t('st.unknown'))}
 </span>
}

export function statusLabel(status?: string): string {
  if (!status) return ''
  return labels[status] ? t(labels[status]) : t('st.unknown')
}
