// Product job records are persisted by DOMINION Node and executed by stock Pi.
// These are projections of /product-api/jobs, not a parallel SDK or agent engine.
export type PiProductJob={
 id:string
 kind:string
 status:string
 input?:{prompt?:string;workspaceDir?:string;agentId?:string;providerId?:string;model?:string;toolsEnabled?:boolean}
 profile?:{id?:string;name?:string;displayName?:string}
 nativeSessionId?:string
 createdAt?:string
 queuedAt?:string
 runAt?:string
 finishedAt?:string
 error?:string
 result?:{
  text?:string
  tokens?:number
  calls?:number
  taskOutcome?:string
  verification?:Array<{type:string;target:string;passed:boolean;reason?:string}>
 }
 executions?:Array<{
  id:string;agentId?:string;sessionId?:string;status?:string
  taskOutcome?:string;tokens?:number;calls?:number
  providerId?:string;model?:string;startedAt?:string;finishedAt?:string
 }>
}
export const piJobRunning=(job:Pick<PiProductJob,'status'>)=>['queued','running','cancelling'].includes(job.status)
export const piJobSession=(job:PiProductJob)=>job.nativeSessionId||job.executions?.slice().reverse().find(e=>Boolean(e.sessionId))?.sessionId
export const piJobVerified=(job:PiProductJob)=>job.result?.taskOutcome==='succeeded'
