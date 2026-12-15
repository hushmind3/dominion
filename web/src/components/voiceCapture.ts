/** PCM mono WAV accepted by the local whisper-cli endpoint. Averaging each
 * source interval avoids the aliased, nearest-neighbour 48k -> 16k capture. */
export function encodePcm16Wav(samples: Float32Array, inputRate: number): Blob {
 const outputRate = 16000
 if (!Number.isFinite(inputRate) || inputRate <= 0) throw new RangeError('Invalid audio sample rate')
 const ratio = inputRate / outputRate
 const length = Math.floor(samples.length / ratio)
 const buffer = new ArrayBuffer(44 + length * 2)
 const view = new DataView(buffer)
 const write = (offset: number, value: string) => {
  for (let i = 0; i < value.length; i++) view.setUint8(offset + i, value.charCodeAt(i))
 }
 write(0, 'RIFF'); view.setUint32(4, 36 + length * 2, true)
 write(8, 'WAVE'); write(12, 'fmt ')
 view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true)
 view.setUint32(24, outputRate, true); view.setUint32(28, outputRate * 2, true)
 view.setUint16(32, 2, true); view.setUint16(34, 16, true)
 write(36, 'data'); view.setUint32(40, length * 2, true)
 for (let i = 0; i < length; i++) {
  const start = Math.floor(i * ratio)
  const end = Math.min(samples.length, Math.max(start + 1, Math.floor((i + 1) * ratio)))
  let total = 0
  for (let source = start; source < end; source++) total += samples[source]
  const value = Math.max(-1, Math.min(1, total / (end - start) || 0))
  view.setInt16(44 + i * 2, value < 0 ? Math.round(value * 32768) : Math.round(value * 32767), true)
 }
 return new Blob([buffer], {type: 'audio/wav'})
}

/** End-of-turn without a tap: once real speech was heard, ~900ms of
 * silence ends the turn so transcription starts immediately instead of
 * waiting for the user to press stop. Pure and unit-testable; the
 * thresholds are defaults the operator ships, never user settings. */
export class SilenceEndpoint {
 private speechMs = 0
 private silenceMs = 0
 private readonly silenceLimitMs: number
 private readonly minSpeechMs: number
 private readonly rmsThreshold: number
 constructor(silenceLimitMs = 900, minSpeechMs = 350, rmsThreshold = 0.015) {
  this.silenceLimitMs = silenceLimitMs
  this.minSpeechMs = minSpeechMs
  this.rmsThreshold = rmsThreshold
 }
 /** Feed one capture chunk; returns true when the turn should end. */
 feed(samples: Float32Array, sampleRate: number): boolean {
  if (!samples.length || !Number.isFinite(sampleRate) || sampleRate <= 0) return false
  let energy = 0
  for (let i = 0; i < samples.length; i++) energy += samples[i] * samples[i]
  const rms = Math.sqrt(energy / samples.length)
  const chunkMs = (samples.length / sampleRate) * 1000
  if (rms >= this.rmsThreshold) {
   this.speechMs += chunkMs
   this.silenceMs = 0
   return false
  }
  if (this.speechMs < this.minSpeechMs) return false
  this.silenceMs += chunkMs
  return this.silenceMs >= this.silenceLimitMs
 }
}
