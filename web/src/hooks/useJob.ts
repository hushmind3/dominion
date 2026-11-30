import {useEffect} from 'react'
import {useRemote} from './useRemote'

export type JobState = {id: string; status: string; error?: string}
export const jobFinished = (status?: string) =>
 status !== undefined && [
  'completed', 'answered_verified', 'answered_unverified',
  'failed', 'cancelled', 'needs_review', 'interrupted',
  'budget_exceeded', 'uncertain', 'exhausted', 'denied',
 ].includes(status)

export function useJob<T extends JobState>(endpoint: string | null, initial: T | null = null) {
 // Native job updates already arrive through the scoped event bridge.
 // Keep a slow poll only as a fallback when a browser/proxy loses SSE.
 const remote = useRemote<T | null>(endpoint, null, true)
 const value = remote.value ?? initial
 const finished = jobFinished(value?.status)
 useEffect(() => {
  if (!endpoint || finished) return
  let live = true
  let timer: ReturnType<typeof setTimeout>
  const schedule = () => {
   timer = setTimeout(async () => {
    await remote.reload()
    if (live) schedule()
   }, 12000)
  }
  schedule()
  return () => {live = false; clearTimeout(timer)}
 }, [endpoint, finished, remote.reload])
 return {...remote, value}
}
