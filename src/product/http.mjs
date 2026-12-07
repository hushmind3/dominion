import {peerExtensionStatus,installPeerExtension} from './install-peer.mjs'
import {memoryExtensionStatus,installMemoryExtension} from './install-memory.mjs'
import {openProductMemory} from './memory.mjs'
import {join} from 'node:path'
import {createPiProductClient} from './pi-run.mjs'
import {openProductWork} from './work.mjs'
import {remoteConfig,openRemote,listenRemote} from './remote.mjs'
import {openChannels} from './channels.mjs'
import {translateText,translationConfig} from './translation.mjs'
import {openSettings} from './settings.mjs'
import {productBackups} from './backup.mjs'
import {openPrivateAttachments} from './private-attachments.mjs'
import {localModelManager} from './local-models.mjs'
const response=(res,status,data)=>{res.writeHead(status,{'content-type':'application/json; charset=utf-8','cache-control':'no-store','x-content-type-options':'nosniff'});res.end(JSON.stringify(data))}
async function readBody(req,limit=262144){
 if(!String(req.headers['content-type']).startsWith('application/json'))throw Object.assign(Error('JSON body required'),{status:415})
 const chunks=[];let size=0;for await(const chunk of req){size+=chunk.length;if(size>limit)throw Object.assign(Error('Body too large'),{status:413});chunks.push(chunk)}
 try{const v=JSON.parse(Buffer.concat(chunks).toString());if(!v||Array.isArray(v)||typeof v!=='object')throw Error();return v}catch{throw Object.assign(Error('Invalid JSON'),{status:400})}
}
export function productMiddleware(agentDir,{pi=createPiProductClient(),dispatch=true}={}){
 if(!agentDir)throw Error('PI_CODING_AGENT_DIR required')
 const dbPath=join(agentDir,'dominion-product.sqlite'),backups=productBackups(agentDir,dbPath)
 const config=remoteConfig();let remote,remoteServer,remoteStarting
 let work,channels,privateFiles,localModels
 const getLocal=()=>localModels??=localModelManager(agentDir,pi)
 const getPrivate=()=>privateFiles??=openPrivateAttachments(dbPath,pi)
 const getWork=()=>work??=openProductWork(dbPath,pi,{dispatch,remote:remote||null})
 const getChannels=()=>channels??=openChannels(dbPath,getWork(),{dispatch})
 const handler=(req,res,next)=>{
  const url=new URL(req.url,'http://localhost'),path=url.pathname
  if(!path.startsWith('/product-api/'))return next()
  const host=req.headers.host||'',origin=req.headers.origin
  if(!/^(127\.0\.0\.1|localhost):4322$/.test(host)||origin&&origin!=='http://'+host||req.headers['sec-fetch-site']==='cross-site')return response(res,403,{error:'Untrusted local request'})
  void (async()=>{
   let db
   try{
    const method=req.method
    if(path==='/product-api/local-models'||path.startsWith('/product-api/local-models/')){
     const local=getLocal(),action=path.slice('/product-api/local-models'.length)
     if(method==='GET'){
      if(!action)return response(res,200,await local.state())
      if(action==='/search')return response(res,200,await local.search(url.searchParams.get('q')))
      if(action==='/info')return response(res,200,await local.info(url.searchParams.get('repo')))
      if(action==='/discover')return response(res,200,await local.discover())
     }
     if(method==='POST'){
      const actions={'/pick':'pick','/import':'importFile','/install':'install','/download':'download','/cancel':'cancel','/load':'load','/stop':'stop','/connect':'connect'}
      if(Object.hasOwn(actions,action))return response(res,200,await local[actions[action]](await readBody(req)))
     }
     return response(res,404,{error:'로컬 모델 기능 없음'})
    }
    if(path==='/product-api/system/backup'&&method==='POST')return response(res,200,await backups.create(await readBody(req)))
    if(path==='/product-api/system/backups'&&method==='GET')return response(res,200,await backups.list())
    if(path==='/product-api/system/backup-keys'&&method==='GET')return response(res,200,await backups.keyStatus())
    if(path==='/product-api/system/backup-keys/rotate'&&method==='POST'){await readBody(req);return response(res,200,await backups.rotate())}
    if(path==='/product-api/system/maintenance'&&method==='GET')return response(res,200,backups.status())
    if(path==='/product-api/system/maintenance'&&method==='POST')return response(res,200,backups.setMaintenance((await readBody(req)).enabled))
    if(path==='/product-api/system/restore'&&method==='POST')return response(res,200,await backups.restore(await readBody(req)))
    if(path==='/product-api/system/secret-key'&&method==='GET')return response(res,200,backups.secretStatus())
    if(path==='/product-api/settings/owner-profile'){const settings=openSettings(dbPath);try{if(method==='GET')return response(res,200,settings.owner());if(method==='POST')return response(res,200,settings.saveOwner(await readBody(req,1600000)))}finally{settings.close()}}
    const learning=path.match(/^\/product-api\/sessions\/([^/]+)\/learn$/);if(learning&&method==='POST'){return response(res,202,await getWork().enqueuePrivateLearning(decodeURIComponent(learning[1]),await readBody(req)))}
    if(path==='/product-api/rooms/peer-extension'&&method==='GET')return response(res,200,await peerExtensionStatus(agentDir))
    if(path==='/product-api/rooms/peer-extension'&&method==='POST'){const body=await readBody(req);if(body.confirm!==true)return response(res,400,{error:'사용자 확인 필요'});return response(res,200,await installPeerExtension(agentDir))}
    if(path==='/product-api/memory/extension'&&method==='GET')return response(res,200,await memoryExtensionStatus(agentDir))
    if(path==='/product-api/memory/extension'&&method==='POST'){const body=await readBody(req);if(body.confirm!==true)return response(res,400,{error:'사용자 확인 필요'});return response(res,200,await installMemoryExtension(agentDir))}
    if(path==='/product-api/channels'||path.startsWith('/product-api/channels/')){
     const c=getChannels()
     if(path==='/product-api/channels/catalog'&&method==='GET')return response(res,200,c.catalog())
     if(path==='/product-api/channels'&&method==='GET')return response(res,200,c.list())
     if(path==='/product-api/channels'&&method==='POST')return response(res,200,c.save(await readBody(req)))
     const m=path.match(/^\/product-api\/channels\/([^/]+)(?:\/(diagnose))?$/)
     if(m){const id=decodeURIComponent(m[1]);if(!m[2]&&method==='DELETE')return response(res,200,c.remove(id));if(m[2]==='diagnose'&&method==='POST')return response(res,200,await c.diagnose(id))}
     return response(res,404,{error:'채널 기능 없음'})
    }
    if(path==='/product-api/policies'&&method==='GET')return response(res,200,getWork().policies())
    if(path==='/product-api/policy-searches'&&method==='GET')return response(res,200,getWork().policySearches())
    if(path==='/product-api/policies'&&method==='POST')return response(res,201,getWork().registerPolicy(await readBody(req)))
    if(path==='/product-api/policies/propose'&&method==='POST')return response(res,200,getWork().proposePolicies())
    if(path==='/product-api/policies/experiment'&&method==='POST')return response(res,202,await getWork().enqueuePolicyExperiment(await readBody(req)))
    if(path==='/product-api/policies/activate'&&method==='POST')return response(res,200,getWork().activatePolicy(await readBody(req)))
    if(path==='/product-api/activity/teams'&&method==='GET')return response(res,200,getWork().activityTeams())
    if(path==='/product-api/activity/teams/start'&&method==='POST')return response(res,202,await getWork().startTeam(await readBody(req)))
    const artifact=path.match(/^\/product-api\/activity\/teams\/([^/]+)\/artifacts\/([^/]+)(?:\/(apply|reject))?$/);if(artifact){const id=decodeURIComponent(artifact[1]),task=decodeURIComponent(artifact[2]);if(!artifact[3]&&method==='GET')return response(res,200,getWork().reviewRemoteArtifact(id,task));if(artifact[3]&&method==='POST'){const b=await readBody(req);return response(res,200,getWork().decideRemoteArtifact(id,task,artifact[3]==='apply'?{approved:b.approved,reviewDigest:b.reviewDigest}:{rejected:b.rejected}))}}
    const team=path.match(/^\/product-api\/activity\/teams\/([^/]+)\/(stop|resume)$/);if(team&&method==='POST')return response(res,200,getWork().teamControl(decodeURIComponent(team[1]),team[2]))
    if(path==='/product-api/transfer'&&method==='GET')return response(res,200,getWork().transfer())
    if(path==='/product-api/transfer/agents'&&method==='GET')return response(res,200,await getWork().transferAgents(url.searchParams.get('principleId')))
    if(path==='/product-api/transfer'&&method==='POST')return response(res,200,await getWork().setTransfer(await readBody(req)))
    if(path==='/product-api/transfer/experiments'&&method==='POST')return response(res,202,await getWork().enqueueExperiment(await readBody(req)))
    if(method==='GET'&&path==='/product-api/synergy'){db=openProductMemory(dbPath);return response(res,200,{...getWork().growth(),algorithmStats:db.algorithmStats()})}
    if(method==='GET'&&path==='/product-api/model-usage')return response(res,200,getWork().usage())
    if(method==='GET'&&path==='/product-api/improvements')return response(res,200,getWork().improvements())
    const decision=path.match(/^\/product-api\/improvements\/([^/]+)\/(approve|reject)$/);if(decision&&method==='POST')return response(res,200,getWork().decideImprovement(decodeURIComponent(decision[1]),decision[2]))
    if(method==='GET'&&path==='/product-api/experience')return response(res,200,getWork().experience())
    if(path==='/product-api/translate/config'&&method==='GET')return response(res,200,translationConfig())
    if(path==='/product-api/translate'&&method==='POST')return response(res,200,await translateText(await readBody(req)))
    const attachment=path.match(/^\/product-api\/attachments\/([^/]+)\/content$/)
    if(attachment&&method==='GET'){
     const id=decodeURIComponent(attachment[1]),f=await getPrivate().read(id)||getWork().readAttachment(id)
     const encoded=encodeURIComponent(f.name).replace(/[!'()*]/g,c=>'%'+c.charCodeAt(0).toString(16).toUpperCase())
     res.writeHead(200,{'content-type':f.isImage?f.mime:f.mime==='application/pdf'?'application/pdf':f.mime==='text/plain'?'text/plain; charset=utf-8':'application/octet-stream','content-disposition':(f.isImage?'inline':'attachment')+"; filename=\"attachment\"; filename*=UTF-8''"+encoded,'content-length':f.data.length,'x-content-type-options':'nosniff','cache-control':'private, no-store','content-security-policy':"default-src 'none'; sandbox"})
     return res.end(f.data)
    }
    if(path==='/product-api/attachments'&&method==='POST'){const b=await readBody(req,12*1024*1024);return response(res,201,b.roomId!==undefined?getWork().uploadAttachment(b):await getPrivate().upload(b))}
    if(path==='/product-api/attachments/private/prepare'&&method==='POST')return response(res,200,await getPrivate().prepare(await readBody(req)))
    if(path==='/product-api/attachments/private'&&method==='GET')return response(res,200,await getPrivate().list(url.searchParams.get('sessionId')))
    if(path==='/product-api/attachments/private'&&method==='DELETE')return response(res,200,await getPrivate().purge(url.searchParams.get('sessionId')))
    if(path==='/product-api/rooms'||path.startsWith('/product-api/rooms/')||path==='/product-api/jobs'||path.startsWith('/product-api/jobs/')){
     const w=getWork()
     if(path==='/product-api/rooms'&&method==='GET')return response(res,200,w.listRooms())
     if(path==='/product-api/rooms'&&method==='POST')return response(res,200,await w.saveRoom(await readBody(req)))
     if(path==='/product-api/jobs'&&method==='GET')return response(res,200,w.jobs())
     if(path==='/product-api/jobs'&&method==='POST')return response(res,202,await w.createJob(await readBody(req)))
     const learn=path.match(/^\/product-api\/rooms\/([^/]+)\/knowledge\/learn$/);if(learn&&method==='POST')return response(res,202,w.enqueueLearning(decodeURIComponent(learn[1])))
     let m=path.match(/^\/product-api\/rooms\/([^/]+)(?:\/([^/]+))?$/)
     if(m){const id=decodeURIComponent(m[1]),action=m[2]
      if(!action&&method==='GET')return response(res,200,w.room(id))
      if(!action&&method==='DELETE')return response(res,200,w.remove(id))
      if(action==='messages'&&method==='GET')return response(res,200,w.messages(id))
      if(action==='messages'&&method==='POST')return response(res,202,await w.submit(id,await readBody(req)))
      if(action==='knowledge'&&method==='GET')return response(res,200,w.knowledge(id))
      if(action==='knowledge'&&method==='POST')return response(res,202,w.enqueueLearning(id))
      if(action==='state'&&method==='GET')return response(res,200,w.state(id))
      if(action==='stop'&&method==='POST')return response(res,200,w.stop(id))
      if(action==='reset'&&method==='POST')return response(res,200,w.reset(id))
      if(action==='system-prompt'&&method==='GET'){
       const room=w.room(id),catalog=await pi.catalog(room.cwd),a=catalog.agents.find(a=>a.id===url.searchParams.get('agentId')&&room.agentIds.includes(a.id))
       if(!a)return response(res,404,{error:'참가자 없음'})
       const nativeId=room.nativeSessions[a.id]
       if(!nativeId)return response(res,409,{error:'첫 발언 후 실제 Pi 프롬프트를 조회할 수 있습니다.'})
       const d=await pi.call('/api/agent/'+encodeURIComponent(nativeId))
       if(!d.running||typeof d.state?.systemPrompt!=='string')return response(res,409,{error:'Pi 런타임의 실제 프롬프트를 조회할 수 없습니다.'})
       return response(res,200,{agentId:a.id,persona:a.systemPrompt||'',systemPrompt:d.state.systemPrompt,prompt:d.state.systemPrompt})
      }
     }
     m=path.match(/^\/product-api\/jobs\/([^/]+)(?:\/([^/]+))?$/)
     if(m){const id=decodeURIComponent(m[1]),action=m[2];if(!action&&method==='GET'){const j=w.getJob(id);return response(res,j?200:404,j||{error:'작업 없음'})}if(action==='cancel'&&method==='POST')return response(res,200,w.cancel(id));if(action==='steer'&&method==='POST')return response(res,200,await w.steer(id,await readBody(req)));if(action==='retry'&&method==='POST')return response(res,202,await w.retryJob(id,await readBody(req)))}
     return response(res,501,{error:'이 제품 기능은 아직 연결되지 않았습니다.'})
    }
    db=openProductMemory(dbPath);
    if(path==='/product-api/algorithms'&&method==='GET')return response(res,200,db.algorithms())
    if(path==='/product-api/algorithms'&&method==='POST')return response(res,201,db.registerAlgorithm(await readBody(req)))
    const algorithm=path.match(/^\/product-api\/algorithms\/([^/]+)\/activate$/);if(algorithm&&method==='POST'){const b=await readBody(req);return response(res,200,db.activateAlgorithm(decodeURIComponent(algorithm[1]),b.force))}
    const source=path.match(/^\/product-api\/memory\/source\/([^/]+)$/);if(source&&method==='GET')return response(res,200,db.sourceMessage(decodeURIComponent(source[1])))
    const restore=path.match(/^\/product-api\/memory\/restore\/([^/]+)$/);if(restore&&method==='POST')return response(res,200,db.restoreArchived(decodeURIComponent(restore[1])))
    if(path==='/product-api/memory/maintenance'&&method==='POST'){const b=await readBody(req);return response(res,200,db.maintenance({apply:b.confirm===true}))}
    if(path==='/product-api/memories'&&method==='GET')return response(res,200,db.list())
    if(path==='/product-api/memories'&&method==='POST')return response(res,201,db.add(await readBody(req)))
    let m=path.match(/^\/product-api\/memory\/revise\/([^/]+)$/);if(m&&method==='POST')return response(res,200,db.revise(decodeURIComponent(m[1]),await readBody(req)))
    m=path.match(/^\/product-api\/memory\/transitions\/([^/]+)$/);if(m&&method==='GET')return response(res,200,db.transitions(decodeURIComponent(m[1])))
    m=path.match(/^\/product-api\/memories\/([^/]+)$/);if(m&&method==='DELETE')return response(res,200,db.remove(decodeURIComponent(m[1])))
    return response(res,404,{error:'Product endpoint not found'})
   }catch(e){return response(res,e.status||500,{error:e.status?e.message:'제품 데이터 처리 실패'})}finally{db?.close()}
  })()
 }
 handler.close=async()=>{await localModels?.close();privateFiles?.close();await channels?.close();await work?.close();await remoteStarting?.catch(()=>{});await remoteServer?.close();remote?.close()}
 handler.start=()=>{if(config&&dispatch){remote=openRemote(dbPath,{allowedWorkers:Object.keys(config.tokens),enabled:false});remote.recover();remoteStarting=listenRemote(remote,config).then(s=>{remoteServer=s;remote.enable();console.log('Remote Pi listener 127.0.0.1:'+s.port)}).catch(e=>{console.error('Remote listener failed: '+e.message);throw e});void remoteStarting.catch(()=>{})}getWork();getChannels()}
 return handler
}
