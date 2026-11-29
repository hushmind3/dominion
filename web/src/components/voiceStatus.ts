import {apiFetch} from '../api'
import {cachedAsync} from './cachedAsync'

export type VoiceEngineStatus={
 whisper?:{available?:boolean;languages?:string[];language?:string}
 piper?:{available?:boolean}
}

/** Status detection searches installed local engines; a single shared request
 * replaces one request per message SpeakButton. */
export const loadVoiceEngineStatus=cachedAsync(async():Promise<VoiceEngineStatus>=>{
 const response=await apiFetch('/api/voice/status')
 if(!response.ok)throw new Error('Voice status HTTP '+response.status)
 return response.json() as Promise<VoiceEngineStatus>
})
