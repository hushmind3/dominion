/** Pure SSE invalidation map. Unknown events do not invalidate the whole UI. */
export type RefreshScope = {targets:string[];sessions:string[];rooms:string[];resync?:boolean}
type BusRow = Record<string,unknown>
export type BusChange = {type?:string;kind?:string;record?:BusRow;message?:BusRow;approval?:BusRow;sessionId?:string;roomId?:string;jobId?:string;runKind?:string;runId?:string;sourceMessageId?:string;agentId?:string;eventSeq?:number;schemaVersion?:number;resyncRequired?:boolean}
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
 // A bounded journal can expire while the tab is disconnected. Its gap
 // receipt must resynchronize all mounted data consumers, including the
 // selected Room transcript, rather than silently leaving stale results.
 if(event.type==='event_gap' && event.resyncRequired===true)
  return {targets:['*'],sessions:[],rooms:[],resync:true}
 const targets=new Set<string>(), sessions=new Set<string>(), rooms=new Set<string>()
 const add=(...routes:string[])=>routes.forEach(route=>targets.add(route))
 const row=event.record
 const input=child(row,'input')
 const session=field(row,'sessionId')||field(input,'sessionId')||field(event.message,'session_id')||field(event.message,'sessionId')||field(event.approval,'sessionId')||event.sessionId
 const room=field(row,'roomId')||field(input,'roomId')||event.roomId
 if(session)sessions.add(session)
 if(room)rooms.add(room)
 if(event.type==='record'){
  const id=field(row,'id')
  switch(event.kind){
   case 'session':add('/api/sessions');break
   case 'message':add('/api/sessions');if(session)add('/api/sessions/'+encoded(session)+'/messages');break
   case 'room':add('/api/rooms');if(id){rooms.add(id);add('/api/rooms/'+encoded(id)+'/state')}break
   case 'agent':add('/api/agents');break
   case 'provider':add('/api/providers');break
   case 'job':add('/api/jobs');if(id)add('/api/jobs/'+encoded(id));break
   case 'execution':add('/api/executions');break
   case 'execution_operation':{
    add('/api/executions')
    const run=field(row,'runId')||field(row,'executionId')
    if(run)add('/api/executions/'+encoded(run)+'/operations')
    break
   }
   case 'task_team_work':add('/api/executions');break
   case 'managed_team':case 'managed_team_task':case 'remote_task':case 'remote_worker':
    add('/api/activity/teams');break
   case 'approval':add('/api/approvals');break
   case 'mcp':add('/api/mcp','/api/mcp/discover');break
   case 'skill':add('/api/skills');break
   case 'channel':add('/api/channels');break
   case 'oauth_config':case 'oauth_connection':add('/api/oauth/providers','/api/oauth/connections');break
   case 'sdk_run':add('/api/sdk/runs');if(id)add('/api/sdk/runs/'+encoded(id));break
   case 'memory':add('/api/memories','/api/memory/*');break
   case 'experience':add('/api/experience','/api/memory/*');break
   default:
    if(event.kind?.startsWith('model_'))add('/api/model-library/*')
    break
  }
  if(event.kind==='job'&&field(row,'kind')?.startsWith('model_'))add('/api/model-library/*')
 }else if(event.type==='run_state' && event.schemaVersion===1 && typeof event.eventSeq==='number'){
  // The same durable state stream is used by Rust and TypeScript SDKs.
  // Update only the corresponding product surface; never reload menus.
  if(event.runKind==='job'){
   add('/api/jobs')
   if(event.runId)add('/api/jobs/'+encoded(event.runId))
  }else if(event.runKind==='execution'||event.runKind==='task_team_work'){
   add('/api/executions')
   if(event.runKind==='execution'&&event.runId)
    add('/api/executions/'+encoded(event.runId)+'/operations')
  }else if(['managed_team','managed_team_task','remote_task'].includes(event.runKind||'')){
   add('/api/activity/teams')
  }else if(event.runKind==='room_work_assignment'){
   add('/api/rooms')
  }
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
 return scope.resync===true||scope.rooms.includes(roomId)||
  (Boolean(sessionId)&&scope.sessions.includes(sessionId!))
}

/** Combine bursts into one deterministic scope; no per-event network fetch. */
export function mergeRefreshScopes(base:RefreshScope,next:RefreshScope):RefreshScope {
 return {
  targets:base.targets.includes('*')||next.targets.includes('*')?['*']:[...new Set([...base.targets,...next.targets])],
  sessions:[...new Set([...base.sessions,...next.sessions])],
  rooms:[...new Set([...base.rooms,...next.rooms])],
  ...(base.resync||next.resync?{resync:true}:{})
 }
}
export const emptyRefreshScope=():RefreshScope=>({targets:[],sessions:[],rooms:[]})
