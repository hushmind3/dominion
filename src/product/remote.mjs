// Optional remote-only coordinator. Port of remote.rs (2a3ce003).
// No desktop API exposure, no remote shell, no automatic replay of uncertain work.
import {validateArtifactPaths,validateArtifacts} from './remote-artifacts.mjs'
import {DatabaseSync} from 'node:sqlite'
import {createServer} from 'node:http'
import {randomUUID,createHash,timingSafeEqual} from 'node:crypto'
import {mkdirSync} from 'node:fs'
import {dirname} from 'node:path'
const LEASE=45000,TTL=90000
const fail=(message,status=409)=>{throw Object.assign(Error(message),{status})}
const validId=x=>typeof x==='string'&&/^[A-Za-z0-9_-]{1,80}$/.test(x)
const agentId=x=>typeof x==='string'&&/^[A-Za-z0-9_:.-]{1,120}$/.test(x)
const epoch=x=>typeof x==='string'&&/^[0-9a-f-]{36}$/i.test(x)
const digest=x=>createHash('sha256').update(x).digest()
export function remoteConfig(env=process.env){
 if(!env.DOMINION_REMOTE_LISTEN)return null
 const match=env.DOMINION_REMOTE_LISTEN.match(/^127\.0\.0\.1:(\d+)$/)
 if(!match||Number(match[1])<1024||Number(match[1])>65535)throw Error('Remote listener must be 127.0.0.1:1024..65535; use private HTTPS tunnel')
 const tokens=JSON.parse(env.DOMINION_REMOTE_WORKER_TOKENS||'{}')
 if(!tokens||Array.isArray(tokens)||typeof tokens!=='object'||!Object.keys(tokens).length||Object.entries(tokens).some(([id,t])=>!validId(id)||typeof t!=='string'||t.length<32||t.length>512||/[^\x21-\x7e]/.test(t)||/REPLACE_WITH|PASTE_A_|SAME_WORKER_SECRET/i.test(t))||new Set(Object.values(tokens)).size!==Object.keys(tokens).length)throw Error('Distinct per-worker tokens required in DOMINION_REMOTE_WORKER_TOKENS JSON')
 return {port:Number(match[1]),tokens}
}
export function openRemote(filename,{clock=Date.now,allowedWorkers,enabled=true}={}){
 mkdirSync(dirname(filename),{recursive:true,mode:0o700})
 const db=new DatabaseSync(filename);db.exec('PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000; CREATE TABLE IF NOT EXISTS product_remote(kind TEXT NOT NULL,id TEXT NOT NULL,body TEXT NOT NULL,PRIMARY KEY(kind,id));')
 const get=(kind,id)=>{const r=db.prepare('SELECT body FROM product_remote WHERE kind=? AND id=?').get(kind,id);return r?JSON.parse(r.body):null}
 const list=kind=>db.prepare('SELECT body FROM product_remote WHERE kind=? ORDER BY rowid').all(kind).map(r=>JSON.parse(r.body))
 const put=(kind,r)=>{db.prepare('INSERT INTO product_remote VALUES(?,?,?) ON CONFLICT(kind,id) DO UPDATE SET body=excluded.body').run(kind,r.id,JSON.stringify(r));return r}
 const tx=fn=>{db.exec('BEGIN IMMEDIATE');try{const out=fn();db.exec('COMMIT');return out}catch(e){db.exec('ROLLBACK');throw e}}
 const update=(kind,r,fields)=>put(kind,{...r,...fields})
 const expire=()=>{for(const t of list('task'))if(t.status==='running'&&t.leaseUntilMs<=clock())update('task',t,{status:'needs_review',error:'원격 실행 임대 만료',finishedAtMs:clock()})}
 const owned=b=>{const w=get('worker',b.workerId);if(!w||w.workerEpoch!==b.workerEpoch)fail('Worker identity mismatch');return w}
 const permitted=id=>!allowedWorkers||allowedWorkers.includes(id)
 const available=(id,a,readOnly=true)=>{if(!enabled||!permitted(id))fail('원격 제어면 또는 Worker 비활성');const w=get('worker',id);if(!w||clock()-w.lastHeartbeatMs>TTL||!w.agents.includes(a)||!readOnly&&!w.allowWrites)fail('원격 Worker 오프라인 또는 에이전트 불일치');return w}
 const lease=b=>{const w=owned(b),t=get('task',b.taskId);if(!t||t.status!=='running'||t.workerId!==w.id||t.workerEpoch!==w.workerEpoch||t.leaseId!==b.leaseId||t.leaseUntilMs<=clock())fail('Stale or expired lease');return t}
 function rpc(action,b){
  if(!enabled||!permitted(b.workerId))fail('Remote worker disabled',403)
  if(!validId(b.workerId)||!epoch(b.workerEpoch))fail('Invalid identity',400)
  return tx(()=>{
   expire()
   if(action==='register'){
    if(!Array.isArray(b.agents)||!b.agents.length||b.agents.length>32||b.agents.some(a=>!agentId(a)))fail('Invalid agents',400)
    const old=get('worker',b.workerId)
    if(old&&old.workerEpoch!==b.workerEpoch)fail('Worker epoch differs; owner must use a new worker ID')
    put('worker',{id:b.workerId,workerEpoch:b.workerEpoch,agents:[...new Set(b.agents)],allowWrites:b.allowWrites===true,lastHeartbeatMs:clock()})
    return {registered:true,protocolVersion:4,leaseMs:LEASE,heartbeatMs:12000}
   }
   const w=owned(b);update('worker',w,{lastHeartbeatMs:clock()})
   if(action==='heartbeat')return {alive:true}
   if(action==='claim'){
    // A lost claim response cannot cause a second execution. Require a
    // fresh claim after the previous lease is terminal; never reattach.
    if(list('task').some(t=>t.workerId===w.id&&t.status==='running'))return {task:null}
    const t=list('task').find(t=>t.workerId===w.id&&t.status==='queued'&&w.agents.includes(t.agentId)&&(t.readOnly||w.allowWrites))
    if(!t)return {task:null}
    const saved=update('task',t,{status:'running',workerEpoch:w.workerEpoch,leaseId:randomUUID(),leaseUntilMs:clock()+LEASE,startedAtMs:clock()})
    return {task:{id:saved.id,agentId:saved.agentId,prompt:saved.prompt,readOnly:saved.readOnly,artifactBases:saved.artifactBases||[],leaseId:saved.leaseId,leaseUntilMs:saved.leaseUntilMs}}
   }
   if(action==='renew'){const t=lease(b);const next=update('task',t,{leaseUntilMs:clock()+LEASE});return {renewed:true,leaseUntilMs:next.leaseUntilMs,cancelRequested:!!next.cancelRequested}}
   if(action==='settle'){
    const old=get('task',b.taskId)
    if(old?.settlementId&&old.workerId===w.id&&old.workerEpoch===w.workerEpoch&&old.leaseId===b.leaseId&&old.settlementId===b.settlementId)return {status:old.status,replayed:true}
    const t=lease(b)
    if(!epoch(b.settlementId)||!['completed','failed','cancelled','needs_review'].includes(b.jobStatus))fail('Invalid terminal receipt',400)
    if(typeof b.answer!=='string'||Buffer.byteLength(b.answer)>48000)fail('Invalid read-only result',400)
    if(b.jobStatus==='completed'&&(typeof b.sessionId!=='string'||!b.sessionId||b.sessionId.length>160))fail('Missing Pi session',400)
    const artifacts=b.jobStatus==='completed'&&!t.cancelRequested?validateArtifacts(t.artifactBases||[],b.artifacts||[]):[]
    const status=t.cancelRequested?'needs_review':b.jobStatus==='completed'?'completed':'needs_review'
    update('task',t,{status,settlementId:b.settlementId,reportedJobStatus:b.jobStatus,sessionId:typeof b.sessionId==='string'?b.sessionId.slice(0,160):undefined,answer:b.answer,artifacts,artifactApplyStatus:status==='completed'&&!t.readOnly?'pending':'not_required',finishedAtMs:clock()})
    return {status}
   }
   fail('Unknown route',404)
  })
 }
 function submit({teamId,nodeId,workerId,agentId:aid,prompt,readOnly=true,artifactBases=[]}){
  if(typeof prompt!=='string'||!prompt.trim()||Buffer.byteLength(prompt)>8000)fail('Remote prompt 1..8000 bytes',400)
  validateArtifactPaths(artifactBases.map(b=>b.path),readOnly);if(artifactBases.some(b=>b.expectedSha256!==null&&!/^[a-f0-9]{64}$/.test(b.expectedSha256)))fail('Invalid baseline',400)
  return tx(()=>{expire();available(workerId,aid,readOnly);const id='remote-'+digest(JSON.stringify([teamId,nodeId])).toString('hex').slice(0,40),old=get('task',id)
   if(old){if(old.workerId!==workerId||old.agentId!==aid||old.prompt!==prompt||old.readOnly!==readOnly||JSON.stringify(old.artifactBases||[])!==JSON.stringify(artifactBases))fail('Remote task inputs changed');return old}
   return put('task',{id,teamId,nodeId,workerId,agentId:aid,prompt,readOnly,artifactBases,status:'queued',createdAtMs:clock()})
  })
 }
 function markArtifact(id,from,to){return tx(()=>{const t=get('task',id);if(!t||t.status!=='completed'||t.artifactApplyStatus!==from)fail('Artifact state changed');return update('task',t,{artifactApplyStatus:to})})}
 function status(id){return tx(()=>{expire();return get('task',id)})}
 function cancelTeam(id){return tx(()=>{for(const t of list('task').filter(t=>t.teamId===id&&['queued','running'].includes(t.status)))update('task',t,{cancelRequested:true,...(t.status==='queued'?{status:'cancelled'}:{})})})}
 function recover(){return tx(()=>{for(const t of list('task').filter(t=>t.artifactApplyStatus==='applying'))update('task',t,{artifactApplyStatus:'needs_review'});for(const t of list('task').filter(t=>['queued','running'].includes(t.status)))update('task',t,{cancelRequested:true,status:'needs_review',error:'Coordinator restart: no automatic replay'})})}
 return {rpc,submit,status,markArtifact,cancelTeam,recover,available,enable:()=>{enabled=true},workers:()=>list('worker').filter(w=>permitted(w.id)).map(w=>({id:w.id,agents:w.agents,agentCount:w.agents.length,allowWrites:!!w.allowWrites,lastHeartbeatMs:w.lastHeartbeatMs,online:enabled&&clock()-w.lastHeartbeatMs<=TTL})),close:()=>db.close()}
}
export async function listenRemote(remote,config){
 const server=createServer(async(req,res)=>{
  const reply=(status,body)=>{res.writeHead(status,{'content-type':'application/json','cache-control':'no-store','x-content-type-options':'nosniff'});res.end(JSON.stringify(body))}
  try{
   const match=req.url?.match(/^\/v1\/remote\/(register|heartbeat|claim|renew|settle)$/)
   if(req.method!=='POST'||!match)return reply(404,{error:'Not found'})
   if(req.headers.origin||req.headers['sec-fetch-site'])return reply(403,{error:'Browser requests prohibited'})
   const id=req.headers['x-dominion-worker-id'],token=req.headers['x-dominion-remote-token']
   if(typeof id!=='string'||!Object.hasOwn(config.tokens,id)||typeof token!=='string'||token.length>512||!timingSafeEqual(digest(token),digest(config.tokens[id])))return reply(401,{error:'Unauthorized'})
   if(!String(req.headers['content-type']).startsWith('application/json'))return reply(415,{error:'JSON required'})
   let size=0;const chunks=[];for await(const c of req){size+=c.length;if(size>1048576)fail('Body too large',413);chunks.push(c)}
   const b=JSON.parse(Buffer.concat(chunks).toString())
   if(!b||b.workerId!==id)return reply(403,{error:'Worker mismatch'})
   return reply(200,remote.rpc(match[1],b))
  }catch(e){return reply(e.status||400,{error:e.status?e.message:'Invalid remote request'})}
 })
 server.requestTimeout=20000;server.headersTimeout=10000
 await new Promise((resolve,reject)=>{server.once('error',reject);server.listen(config.port,'127.0.0.1',resolve)})
 return {port:server.address().port,close:()=>new Promise(resolve=>{server.close(resolve);server.closeAllConnections()})}
}
