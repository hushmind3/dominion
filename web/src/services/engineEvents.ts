import {classifyRefreshEvent, emptyRefreshScope, mergeRefreshScopes, type BusChange} from '../refreshEvents'
import {subscribeDominionEvents} from '../eventStream'

/** One authenticated event bridge owns reconnect recovery and burst coalescing. */
export function connectEngineEvents(onStatus: () => void, onApprovals: () => void) {
 const timers = new Map<string, ReturnType<typeof setTimeout>>()
 let pending = emptyRefreshScope()
 const schedule = (key: string, delay: number, action: () => void) => {
  if (timers.has(key)) return
  timers.set(key, setTimeout(() => {timers.delete(key); action()}, delay))
 }
 const refreshAll=()=>window.dispatchEvent(new Event('dominion-refresh'))
 const disconnect = subscribeDominionEvents((item:BusChange) => {
  if (item.type === 'room_event') {
   window.dispatchEvent(new CustomEvent('dominion-room-event', {detail: item}))
   return
  }
  const next = classifyRefreshEvent(item)
  if (next.targets.length || next.rooms.length || next.sessions.length) {
   pending = mergeRefreshScopes(pending, next)
   schedule('refresh', 100, () => {
    const batch = pending
    pending = emptyRefreshScope()
    window.dispatchEvent(new CustomEvent('dominion-data-change', {detail: batch}))
   })
  }
  if (item.type === 'approval' || (item.type === 'record' && item.kind === 'approval')) {
   schedule('approvals', 250, onApprovals)
  }
  if (item.type === 'job_event' || item.type === 'goal_event' || item.type === 'execution_event' || (item.type === 'record' && item.kind === 'job')) {
   schedule('status', 250, onStatus)
  }
 }, {
  // On the first connection the UI must reconcile snapshots taken before
  // the tail subscription became active. Reconnects do the same after gaps.
  onConnected: () => {refreshAll();onStatus();onApprovals()},
  onDisconnected: onStatus,
  // A bounded server journal may have trimmed old events. Its current state
  // is authoritative; do not infer completion from an incomplete event tail.
  onGap: ()=>schedule('gap',100,refreshAll),
 })
 return () => {
  disconnect()
  for (const timer of timers.values()) clearTimeout(timer)
  timers.clear()
  pending=emptyRefreshScope()
 }
}
