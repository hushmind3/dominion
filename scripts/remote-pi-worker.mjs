// Outbound-only Worker for a deliberately configured trusted coordinator.
import {artifactBaseline,collectArtifacts,validateArtifactPaths} from '../src/product/remote-artifacts.mjs'
import {pathDigest} from '../src/product/strategy-transfer.mjs'
import {randomUUID} from 'node:crypto'
import {mkdir,readFile,writeFile} from 'node:fs/promises'
import {join} from 'node:path'
import {setTimeout as delay} from 'node:timers/promises'
import {createPiProductClient} from '../src/product/pi-run.mjs'
const env=process.env,id=env.DOMINION_REMOTE_WORKER_ID,token=env.DOMINION_REMOTE_WORKER_TOKEN
if(!/^[A-Za-z0-9_-]{1,80}$/.test(id||'')||!token||token.length<32||token.length>512)throw Error('Worker ID and dedicated token required')
const endpoint=new URL(env.DOMINION_REMOTE_COORDINATOR_URL)
if(endpoint.username||endpoint.password||endpoint.search||endpoint.hash||endpoint.pathname!=='/'||!(endpoint.protocol==='https:'||endpoint.protocol==='http:'&&['127.0.0.1','localhost','[::1]'].includes(endpoint.hostname)))throw Error('Use a private HTTPS coordinator or loopback')
if(!env.PI_CODING_AGENT_DIR||!env.DOMINION_REMOTE_WORKSPACE||!env.DOMINION_REMOTE_AGENT_IDS)throw Error('Explicit Pi profile, dedicated workspace and allowed agent IDs required')
const pi=createPiProductClient(),dir=await pi.cwd(env.DOMINION_REMOTE_WORKSPACE),allowed=[...new Set(env.DOMINION_REMOTE_AGENT_IDS.split(',').map(s=>s.trim()).filter(Boolean))]
if(!allowed.length||allowed.length>32)throw Error('Choose 1..32 explicitly allowed agent IDs')
const profiles=async()=>{const cat=await pi.catalog(dir);return cat.agents.filter(a=>allowed.includes(a.id)&&a.enabled!==false)}
const initial=await profiles();if(initial.length!==allowed.length)throw Error('Allowed agent not available')
await mkdir(env.PI_CODING_AGENT_DIR,{recursive:true,mode:0o700})
const path=join(env.PI_CODING_AGENT_DIR,'remote-epoch-'+id)
try{await writeFile(path,randomUUID(),{flag:'wx',mode:0o600})}catch(e){if(e.code!=='EEXIST')throw e}
const workerEpoch=(await readFile(path,'utf8')).trim()
if(!/^[0-9a-f-]{36}$/i.test(workerEpoch))throw Error('Invalid stored worker epoch')
const identity={workerId:id,workerEpoch},allowWrites=env.DOMINION_REMOTE_ALLOW_WRITES==='1'
async function rpc(action,body={}){
 const r=await fetch(new URL('/v1/remote/'+action,endpoint),{method:'POST',headers:{'content-type':'application/json','x-dominion-worker-id':id,'x-dominion-remote-token':token},body:JSON.stringify({...body,...identity}),redirect:'error',signal:AbortSignal.timeout(12000)})
 let size=0;const parts=[];for await(const c of r.body){size+=c.length;if(size>262144)throw Error('Coordinator response too large');parts.push(c)}
 const d=JSON.parse(Buffer.concat(parts).toString());if(!r.ok)throw Error('Coordinator '+action+' HTTP '+r.status)
 return d
}
let stopping=false,current
for(const name of ['SIGINT','SIGTERM'])process.on(name,()=>{stopping=true;current?.abort(Error('Worker shutdown'))})
const registration=await rpc('register',{agents:allowed,allowWrites});if(registration.protocolVersion!==3)throw Error('Coordinator protocol version mismatch')
console.log('Remote Pi Worker registered: '+id+(allowWrites?' (artifact writer enabled)':' (read-only)'))
while(!stopping){
 try{
  await rpc('heartbeat')
  const {task}=await rpc('claim')
  if(!task){await delay(4000);continue}
  const lease={taskId:task.id,leaseId:task.leaseId},controller=new AbortController();current=controller
  let lost=false,renewing=false,pendingRenew,sessionId,answer='',artifacts=[],jobStatus='needs_review'
  const renew=async()=>{if(renewing||lost)return;renewing=true;try{const v=await rpc('renew',lease);if(v.cancelRequested)controller.abort(Error('Coordinator cancelled'))}catch{lost=true;controller.abort(Error('Remote lease lost'))}finally{renewing=false}}
  const timer=setInterval(()=>{pendingRenew=renew()},10000)
  try{
   if(typeof task.readOnly!=='boolean'||!task.readOnly&&!allowWrites||!allowed.includes(task.agentId)||typeof task.prompt!=='string'||Buffer.byteLength(task.prompt)>8000)throw Error('Invalid task')
   const bases=task.artifactBases||[],paths=validateArtifactPaths(bases.map(b=>b.path),task.readOnly)
   if(JSON.stringify(artifactBaseline(dir,paths))!==JSON.stringify(bases))throw Error('Worker copy differs from coordinator baseline')
   const names=task.readOnly?['read','ls','grep','find']:['read','ls','grep','find','write','edit']
   const profile=(await profiles()).find(a=>a.id===task.agentId);if(!profile)throw Error('Agent unavailable')
   await renew();if(controller.signal.aborted)throw controller.signal.reason
   const result=await pi.run({dir,model:profile,thinking:profile.reasoningEffort,toolsEnabled:true,toolNames:names.filter(n=>!Array.isArray(profile.profile?.tools)||profile.profile.tools.includes(n)),strictTools:true,prompt:[profile.systemPrompt,task.readOnly?'원격 읽기 전용 조사입니다. 파일 변경 및 외부 전송은 허용하지 않습니다.':'승인된 산출물 파일만 수정하세요: '+JSON.stringify(paths)+'. 명령 실행, 외부 전송, 다른 파일 변경 금지.',task.prompt].filter(Boolean).join('\n\n'),signal:controller.signal,onSession:s=>{sessionId=s}})
   if(controller.signal.aborted)throw controller.signal.reason
   if(result.evidence?.complete!==true||result.evidence.receipts.some(r=>!names.includes(r.tool)||['write','edit'].includes(r.tool)&&!paths.some(p=>pathDigest(dir,p)===r.pathDigest)))throw Error('Unexpected tool receipt')
   artifacts=collectArtifacts(dir,bases)
   answer=result.text;while(Buffer.byteLength(answer)>48000)answer=answer.slice(0,Math.floor(answer.length*0.9))
   jobStatus='completed'
  }catch{jobStatus=controller.signal.aborted?'cancelled':'needs_review';answer=''}finally{clearInterval(timer);await pendingRenew;current=undefined}
  if(!lost){const receipt={...lease,settlementId:randomUUID(),sessionId,answer,jobStatus,artifacts:jobStatus==='completed'?artifacts:[]};try{await rpc('settle',receipt)}catch{try{await rpc('settle',receipt)}catch{console.error('Settlement uncertain; no task replay')}}}
 }catch(e){console.error('Worker connection interrupted; no task replay');if(!stopping)await delay(4000)}
}
