import {redactInlineCredentials,formatRunEventDetail} from './runEventPresentation.ts'

type JobLike={
 kind?:string;status?:string;
 result?:unknown;
 promptState?:{result?:unknown}|null
}

/** A native execution is a separate, authoritative record. Job, room, plugin,
 * and remote process IDs are never substituted for its executionId. */
export function nativeExecutionIdFromJob(job:JobLike):string|null{
 if(job.kind!=='prompt')return null
 const result=job.result??job.promptState?.result
 if(!result||typeof result!=='object'||Array.isArray(result))return null
 const record=result as Record<string,unknown>
 const id=record.executionId??record.resumedExecutionId
 return typeof id==='string'&&id.trim().length>0&&id.length<=256
  &&!/[\x00-\x1f\x7f]/.test(id)?id:null
}

/** Job API bodies can contain tool arguments and provider errors. Never
 * expose raw JSON.stringify output as a viewable activity/receipt log. */
export function safeJobResult(result:unknown):string{
 return typeof result==='string'
  ? redactInlineCredentials(result).slice(0,12000)
  : result==null?'':formatRunEventDetail(result).slice(0,12000)
}
export function jobStatusIsNotProof(job:JobLike):boolean{
 return job.kind==='prompt'&&job.status==='completed'
}
