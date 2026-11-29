/** SDK run state is separate from the queued job lifecycle. */
export type SdkRunCategory='active'|'attention'|'complete'|'stopped'|'other'
export function sdkRunCategory(status:string):SdkRunCategory{
 if(['queued','running','planning'].includes(status))return 'active'
 if(['awaiting_approval','needs_review','interrupted','in_doubt','failed','exhausted'].includes(status))return 'attention'
 if(status==='completed')return 'complete'
 if(status==='cancelled'||status==='denied')return 'stopped'
 return 'other'
}
