/** Owner-facing next action derived solely from persisted job and provider
 * records. No simulated "AI is working" statuses or automatic side effects. */
export type HomeNextAction={
 kind:'review'|'failed'|'running'|'connect'|'start'
 page:'activity'|'models'|'chat'
 titleKo:string
 titleEn:string
 descriptionKo:string
 descriptionEn:string
}
type ProviderLike={enabled?:boolean}
type JobLike={status?:string;createdAt?:string;queuedAt?:string}
const byNewest=(a:JobLike,b:JobLike)=>
 String(b.createdAt||b.queuedAt||'').localeCompare(String(a.createdAt||a.queuedAt||''))
export function selectHomeNextAction(providers:ProviderLike[],jobs:JobLike[]):HomeNextAction{
 const ordered=[...jobs].sort(byNewest)
 if(ordered.some(job=>['needs_review','waiting_approval','approval_pending'].includes(job.status||'')))
  return {kind:'review',page:'activity',titleKo:'확인할 작업이 있습니다',titleEn:'A task needs review',
   descriptionKo:'검토·승인 대기 중인 실행을 활동 화면에서 확인하세요.',
   descriptionEn:'Review pending execution and approval evidence in Activity.'}
 if(ordered.some(job=>['failed','error','interrupted'].includes(job.status||'')))
  return {kind:'failed',page:'activity',titleKo:'실패한 실행 확인',titleEn:'Inspect failed execution',
   descriptionKo:'실제 오류 기록과 도구 실행 증거를 확인한 뒤 이어서 진행하세요.',
   descriptionEn:'Inspect recorded errors and tool evidence before resuming.'}
 if(ordered.some(job=>['queued','running','planning','reviewing','repairing','verifying'].includes(job.status||'')))
  return {kind:'running',page:'activity',titleKo:'진행 중인 작업 확인',titleEn:'Inspect running work',
   descriptionKo:'현재 실행 상태와 증거를 활동 화면에서 확인하세요.',
   descriptionEn:'Check live progress and evidence in Activity.'}
 if(!providers.some(provider=>provider.enabled!==false))
  return {kind:'connect',page:'models',titleKo:'사용할 모델을 연결하세요',titleEn:'Connect a model',
   descriptionKo:'제공자나 로컬 모델을 설정하면 대화와 작업을 시작할 수 있습니다.',
   descriptionEn:'Configure a provider or local model before starting.'}
 return {kind:'start',page:'chat',titleKo:'채팅에서 새 작업 시작',titleEn:'Start a task in Chat',
  descriptionKo:'별도의 목표 메뉴 없이 채팅에서 작업을 지시하고 결과를 확인하세요.',
  descriptionEn:'Use Chat to start work and review the result.'}
}
