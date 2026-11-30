import {jsonSseFrames} from '../../../sdk/typescript/src/sse'
import {t} from '../i18n'
import {apiFetch, readJson, responseError} from './transport'
import type {ChatRequest, StreamEvent} from './types'

export async function streamChat(data: ChatRequest, onEvent: (e: StreamEvent) => void, signal: AbortSignal) {
 const res = await apiFetch('/api/chat', {method: 'POST', body: JSON.stringify(data), signal})
 if (!res.ok) throw responseError(res.status, await readJson(res))
 if (!res.body || !res.headers.get('Content-Type')?.startsWith('text/event-stream')) {
  throw Error('No streaming response')
 }
 for await(const value of jsonSseFrames(res.body)) {
  if(!value || typeof value!=='object' || !('type' in value) || typeof value.type!=='string'){
   throw Error(t('request.invalidResponse'))
  }
  const event=value as StreamEvent
  onEvent(event)
  if(event.type==='done')return
 }
 throw Error(t('chat.streamInterrupted'))
}
