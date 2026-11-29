/** Pure SSE invalidation map. Unknown events do not invalidate the whole UI. */
export type RefreshScope = {targets:string[];sessions:string[];rooms:string[]}
type BusRow = Record<string,unknown>
export type BusChange = {type?:string;kind?:string;record?:BusRow;message?:BusRow;approval?:BusRow;runRef?:BusRow;sessionId?:string;roomId?:string;jobId?:string}
const field=(row:BusRow|undefined,name:string):string|undefined=>{
 const value=row?.[name]
 return typeof value==='string'&&value.length>0?value:undefined
}
const child=(row:BusRow|undefined,name:string):BusRow|undefined=>{
 const value=row?.[name]
 return value&&typeof value==='object'&&!Array.isArray(value)?value as BusRow:undefined
}
const encoded=(value:string)=>encodeURIComponent(value)

export function classifyRefreshEvent(event:BusChange):RefreshScope {
 const targets=new Set<string>(), sessions=new Set<string>(), rooms=new Set<string>()
 const add=(...routes:string[])=>routes.forEach(route=>targets.add(route))
 const row=event.record
 const input=child(row,'input')
 const session=field(row,'sessionId')||field(row,'session_id')||field(input,'sessionId')||field(event.message,'session_id')||field(event.message,'sessionId')||field(event.approval,'sessionId')||event.sessionId
 const room=field(row,'roomId')||field(input,'roomId')||event.roomId
 const execution=field(event.runRef,'executionId')||field(row,'executionId')||field(row,'runId')
 if(session)sessions.add(session)
 if(room)rooms.add(room)
 // Native run timelines subscribe to one immutable execution ID, including
 // message, approval and receipt events that carry its typed runRef.
 if(execution)add('/api/executions/'+encoded(execution)+'/events')
 if(event.type==='record'){
  const id=field(row,'id')
  switch(event.kind){
   case 'session':add('/api/sessions');break
   case 'message':add('/api/sessions');if(session)add('/api/sessions/'+encoded(session)+'/messages');break
   case 'room':add('/api/rooms');if(id){rooms.add(id);add('/api/rooms/'+encoded(id)+'/state')}break
   case 'agent':add('/api/agents');break
   case 'provider':add('/api/providers');break
   case 'policy':add('/api/policy');break
   case 'extension_policy':add('/api/extensions/runtime','/api/tools');break
   case 'job':
    add('/api/jobs')
    if(id)add('/api/jobs/'+encoded(id))
    // Native Team views subscribe to their frozen DAG rather than the
    // bounded session overview. Only the affected Team is invalidated.
    const teamId=field(input,'teamJobId')||
     (field(row,'kind')==='team'?id:undefined)
    if(teamId)add('/api/jobs/'+encoded(teamId)+'/team-steps')
    break
   case 'execution':add('/api/executions');if(id)add('/api/executions/'+encoded(id));break
   case 'algorithm':add('/api/algorithms');break
   case 'algorithm_eval':add('/api/algorithms/evaluations');break
   case 'algorithm_usage':case 'strategy_decision':{const executionId=field(row,'executionId')||(event.kind==='strategy_decision'?id:undefined);if(executionId)add('/api/executions/'+encoded(executionId)+'/decisions');break}
   case 'improvement':add('/api/improvements');break
   case 'algorithm_stat':add('/api/algorithms','/api/synergy');break
   case 'agent_growth':add('/api/synergy');break
   case 'experience_principle':case 'experience_rule':case 'principle_usage':case 'learning_case':add('/api/transfer');break
   case 'execution_operation':
    // The execution record owns list counters/status. A tool receipt only
    // changes its own detail journal, not the 200-row execution overview.
    if(execution)add('/api/executions/'+encoded(execution)+'/operations')
    break
   case 'approval':add('/api/approvals');break
   case 'mcp':add('/api/mcp','/api/mcp/discover');break
   case 'skill':add('/api/skills');break
   case 'channel':add('/api/channels');break
   case 'oauth_config':case 'oauth_connection':add('/api/oauth/providers','/api/oauth/connections');break
   case 'sdk_plugin':add('/api/sdk/plugins');break
   case 'sdk_run':add('/api/sdk/runs');if(id)add('/api/sdk/runs/'+encoded(id));break
   case 'memory':case 'experience':add('/api/memory/*');break
   default:
    if(event.kind?.startsWith('model_'))add('/api/model-library/*')
    break
  }
  if(event.kind==='job'&&field(row,'kind')?.startsWith('model_'))add('/api/model-library/*')
 }else if(event.type==='message'){
  add('/api/sessions')
  if(session)add('/api/sessions/'+encoded(session)+'/messages')
 }else if(event.type==='approval'){
  add('/api/approvals')
 }else if(event.type==='job_event'){
  add('/api/jobs')
  if(event.jobId)add('/api/jobs/'+encoded(event.jobId))
 }else if(event.type==='execution_event'){
  add('/api/executions')
  if(execution)add('/api/executions/'+encoded(execution),'/api/executions/'+encoded(execution)+'/operations')
 }else if(event.type==='goal_event'){
  add('/api/jobs')
 }else if(event.type==='channel_status'){
  add('/api/channels')
 }else if(event.type==='audit'){
  add('/api/audit/*','/api/audit')
 }
 return {targets:[...targets],sessions:[...sessions],rooms:[...rooms]}
}

/** A trailing /* matches a nested API family, never unrelated paths. */
export function matchesRefreshTarget(endpoint:string|undefined,targets:readonly string[]):boolean {
 if(!endpoint)return false
 const path=endpoint.split('?')[0]
 return targets.some(target=>target==='*'||target===path||
  (target.endsWith('/*')&&path.startsWith(target.slice(0,-1))))
}

export function matchesRoomRefresh(scope:RefreshScope,roomId:string,sessionId?:string):boolean {
 return scope.rooms.includes(roomId)||
  (Boolean(sessionId)&&scope.sessions.includes(sessionId!))
}

/** Combine bursts into one deterministic scope; no per-event network fetch. */
export function mergeRefreshScopes(base:RefreshScope,next:RefreshScope):RefreshScope {
 return {
  targets:[...new Set([...base.targets,...next.targets])],
  sessions:[...new Set([...base.sessions,...next.sessions])],
  rooms:[...new Set([...base.rooms,...next.rooms])]
 }
}
export const emptyRefreshScope=():RefreshScope=>({targets:[],sessions:[],rooms:[]})
