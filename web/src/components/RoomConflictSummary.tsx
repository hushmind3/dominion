import {useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'
import {rows,scalar,type EvidenceRow} from '../utils/intelligenceView'
export function RoomConflictSummary({resolution}:{resolution:EvidenceRow}){
 useLocale()
 return <details className="my-2 rounded-lg border border-divider p-3 text-xs"><summary>{tx('room.conflict.title')}</summary>
 <p>{tx('room.conflict.policy')}: {scalar(resolution.strategy)} · {tx('room.conflict.preferred')}: {scalar(resolution.outcome)}</p>
 <p>{tx('room.conflict.selected')}: {scalar(resolution.winner?.name||resolution.winner?.agentId)}</p>
 {rows(resolution.claims).map((c,i)=><div key={i} className="mt-1 border-t border-divider-soft pt-1">{scalar(c.agentId)} · {tx('room.conflict.polarity')}: {scalar(c.polarity)} · {tx('room.conflict.score')}: {scalar(c.evidenceScore)}</div>)}
 <p className="mt-2 text-muted">{tx('room.conflict.note')}</p></details>
}
