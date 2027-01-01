import {createServer} from 'node:http'
import {readFile,stat} from 'node:fs/promises'
import {resolve,extname,sep} from 'node:path'
import {randomUUID} from 'node:crypto'

const fault=(message,status=400)=>Object.assign(new Error(message),{status})
const mime={'.html':'text/html; charset=utf-8','.js':'text/javascript; charset=utf-8','.css':'text/css; charset=utf-8','.png':'image/png','.svg':'image/svg+xml','.ico':'image/x-icon','.webp':'image/webp','.woff2':'font/woff2'}
const iso=n=>typeof n==='number'?new Date(n*1000).toISOString():undefined
const row=t=>({id:t.id,title:t.name||t.preview||'새 대화',agentId:'codex',providerId:t.modelProvider,model:t.model??'',createdAt:iso(t.createdAt),updatedAt:iso(t.updatedAt),conversationMode:'agent'})
export function transcript(t){
  return (t.turns??[]).flatMap(turn=>{
    const reasoning=(turn.items??[]).filter(i=>i.type==='reasoning').flatMap(i=>i.summary??[]).join('\n')
    return (turn.items??[]).flatMap(i=>{
      let role,content
      if(i.type==='userMessage'){role='user';content=i.content.filter(x=>x.type==='text').map(x=>x.text).join('\n')}
      else if(i.type==='agentMessage'){role='assistant';content=i.text}
      else return []
      return [{id:i.id,session_id:t.id,role,content,reasoning:role==='assistant'?reasoning:undefined,agent_id:role==='assistant'?'codex':undefined,created_at:iso(turn.startedAt??t.createdAt)}]
    })
  })
}
export function makeServer(rpc,{webRoot,cwd,port=4321,commit=''}){
  const loaded=new Map(),runs=new Map(),approvals=new Map(),listeners=new Set(),usage=new Map(),accountLogin=new Map()
  const pub=e=>{for(const res of listeners)if(!res.destroyed)res.write('data: '+JSON.stringify(e)+'\n\n')}
  const record=(kind,id)=>pub({type:'record',kind,record:{id,sessionId:id}})
  const emit=(run,event)=>{if(!run.res.destroyed&&!run.res.writableEnded)run.res.write('data: '+JSON.stringify(event)+'\n\n')}
  function settle(id,turn){
    const run=runs.get(id);if(!run)return
    if(turn.status==='failed')emit(run,{type:'error',message:turn.error?.message??'Codex turn failed'})
    else if(turn.status==='completed'){
      const last=(turn.items??[]).filter(i=>i.type==='agentMessage').at(-1)??run.last
      if(last)emit(run,{type:'assistant_saved',messageId:last.id})
    }
    emit(run,{type:'done'});run.res.end();runs.delete(id);record('message',id)
    for(const [key,a] of approvals)if(a.sessionId===id)approvals.delete(key)
    pub({type:'approval'})
  }
  rpc.on('notification',({method,params:p})=>{
    if(!p)return
    const id=p.threadId,run=runs.get(id)
    if(method==='thread/tokenUsage/updated'){usage.set(id,p.tokenUsage);return}
    if(method==='account/login/completed'){accountLogin.set(p.loginId,p);pub({type:'record',kind:'provider'});return}
    if(method==='account/updated'){pub({type:'record',kind:'provider'});return}
    if(method==='turn/completed'){settle(id,p.turn);return}
    if(!run)return
    if(method==='turn/started')run.turnId=p.turn.id
    if(method==='item/agentMessage/delta')emit(run,{type:'text',text:p.delta})
    if(method==='item/reasoning/summaryTextDelta'||method==='item/reasoning/textDelta')emit(run,{type:'reasoning',text:p.delta})
    if(method==='item/started'&&p.item?.type!=='agentMessage'&&p.item?.type!=='userMessage'&&p.item?.type!=='reasoning')emit(run,{type:'tool_start',name:p.item?.type})
    if(method==='item/completed'){
      if(p.item?.type==='agentMessage')run.last=p.item
      else if(p.item?.type!=='userMessage'&&p.item?.type!=='reasoning')emit(run,{type:'tool_end',name:p.item?.type})
    }
  })
  rpc.on('request',m=>{
    const p=m.params??{},run=runs.get(p.threadId)
    if(!run||!['item/commandExecution/requestApproval','item/fileChange/requestApproval'].includes(m.method)){
      rpc.reject(m.id,'This GUI does not implement this request');return
    }
    const id=randomUUID(),a={id,requestId:m.id,sessionId:p.threadId,tool:m.method,args:p.command??p.reason??p, status:'pending'}
    approvals.set(id,a);emit(run,{type:'approval',id,tool:a.tool,args:a.args});pub({type:'approval'})
  })
  rpc.on('closed',error=>{for(const [id,run] of runs){emit(run,{type:'error',message:error.message});run.res.end();runs.delete(id)}approvals.clear()})
  const respond=(res,status,value)=>{res.writeHead(status,{'content-type':'application/json; charset=utf-8','cache-control':'no-store','x-content-type-options':'nosniff'});res.end(JSON.stringify(value))}
  async function body(req){if(!req.headers['content-type']?.startsWith('application/json'))throw fault('JSON required',415)
    let n=0;const chunks=[];for await(const chunk of req){n+=chunk.length;if(n>131072)throw fault('Request too large',413);chunks.push(chunk)}
    try{return JSON.parse(Buffer.concat(chunks))}catch{throw fault('Invalid JSON')}
  }
  async function pages(method,params){let cursor=null,rows=[];do{const x=await rpc.call(method,{...params,limit:100,cursor});rows.push(...x.data);if(x.nextCursor===cursor&&cursor!==null)throw fault('Repeated cursor',502);cursor=x.nextCursor}while(cursor&&rows.length<10000);return rows}
  const models=async provider=>pages('model/list',{modelProvider:provider})
  async function providers(){
    const x=await rpc.call('modelProvider/list')
    return Promise.all(x.data.map(async p=>{
      let model='';try{const ms=await models(p.id);model=(ms.find(m=>m.isDefault)??ms.find(m=>!m.hidden))?.id??''}catch{}
      return {id:p.id,name:p.name,kind:p.id==='openai'?'codex':'custom',enabled:true,baseUrl:p.baseUrl??'',model}
    }))
  }
  async function resume(id){
    if(loaded.has(id))return loaded.get(id)
    const result=await rpc.call('thread/resume',{threadId:id,excludeTurns:true})
    loaded.set(id,result.thread);return result.thread
  }
  let loginId
  return createServer(async(req,res)=>{
    try{
      const host=req.headers.host??''
      if(!['127.0.0.1:'+port,'localhost:'+port,'[::1]:'+port].includes(host))return respond(res,403,{error:'Loopback only'})
      if(req.headers.origin&&req.headers.origin!=='http://'+host)return respond(res,403,{error:'Cross-origin request rejected'})
      const u=new URL(req.url,'http://localhost'),path=u.pathname,method=req.method
      if(path==='/api/health'&&method==='GET')return respond(res,rpc.failure?503:200,{branch:'branch2',commit,runtime:'stock-codex',status:rpc.failure?'offline':'ready'})
      if(path==='/api/status'&&method==='GET')return respond(res,200,{agents:1,providers:(await rpc.call('modelProvider/list')).data.length,jobs:runs.size,executions:runs.size})
      if(path==='/api/events'&&method==='GET'){res.writeHead(200,{'content-type':'text/event-stream','cache-control':'no-cache','connection':'keep-alive'});res.write(': connected\n\n');listeners.add(res);const timer=setInterval(()=>res.write(': heartbeat\n\n'),15000);res.on('close',()=>{clearInterval(timer);listeners.delete(res)});return}
      // Official Codex protocol projections: no legacy SDK manifests or registry.
      if(path==='/api/codex/plugins'&&method==='GET')return respond(res,200,await rpc.call('plugin/list',{cwds:[cwd]}))
      if(path==='/api/codex/plugins/install'&&method==='POST'){
        const q=await body(req)
        if(typeof q.pluginName!=='string'||!q.pluginName||(!q.marketplacePath&&!q.remoteMarketplaceName))throw fault('Select a Codex marketplace plugin')
        const catalog=await rpc.call('plugin/list',{cwds:[cwd]})
        const market=catalog.marketplaces.find(m=>q.marketplacePath?m.path===q.marketplacePath:!m.path&&m.name===q.remoteMarketplaceName)
        const plugin=market?.plugins.find(p=>p.name===q.pluginName)
        if(!plugin||plugin.availability!=='AVAILABLE'||plugin.installPolicy==='NOT_AVAILABLE')throw fault('Plugin not available for installation',409)
        return respond(res,200,await rpc.call('plugin/install',{pluginName:plugin.name,...(market.path?{marketplacePath:market.path}:{remoteMarketplaceName:market.name})},180000))
      }
      if(path==='/api/codex/plugins/uninstall'&&method==='POST'){
        const q=await body(req);if(typeof q.pluginId!=='string'||!q.pluginId)throw fault('Plugin ID required')
        return respond(res,200,await rpc.call('plugin/uninstall',{pluginId:q.pluginId}))
      }
      if(path==='/api/codex/skills'&&method==='GET')return respond(res,200,await rpc.call('skills/list',{cwds:[cwd],forceReload:true}))
      if(path==='/api/codex/skills/config'&&method==='POST'){
        const q=await body(req);if(typeof q.path!=='string'||typeof q.enabled!=='boolean')throw fault('Skill path and enabled required')
        const list=await rpc.call('skills/list',{cwds:[cwd]})
        if(!list.data.some(e=>e.skills.some(s=>s.path===q.path)))throw fault('Skill not discovered by Codex',404)
        return respond(res,200,await rpc.call('skills/config/write',{path:q.path,enabled:q.enabled}))
      }
      if(path==='/api/codex/mcp'&&method==='GET')return respond(res,200,{data:await pages('mcpServerStatus/list',{}),nextCursor:null})
      if(path==='/api/codex/mcp/reload'&&method==='POST'){await rpc.call('config/mcpServer/reload');return respond(res,200,{})}
      if(path==='/api/codex/mcp/login'&&method==='POST'){
        const q=await body(req);if(typeof q.name!=='string'||!q.name)throw fault('MCP server name required')
        return respond(res,200,await rpc.call('mcpServer/oauth/login',{name:q.name,...(typeof q.environmentId==='string'?{environmentId:q.environmentId}:{})}))
      }
      if(path==='/api/providers'&&method==='GET')return respond(res,200,await providers())
      if(path==='/api/agents'&&method==='GET')return respond(res,200,[{id:'codex',name:'Codex',systemPrompt:'',providerId:'',model:''}])
      if(path==='/api/approvals'&&method==='GET')return respond(res,200,[...approvals.values()].map(({requestId,...a})=>a))
      if(path==='/api/approvals'&&method==='POST'){const q=await body(req),a=approvals.get(q.id);if(!a||typeof q.allow!=='boolean')throw fault('Approval expired or invalid',409);rpc.reply(a.requestId,{decision:q.allow?'accept':'decline'});approvals.delete(q.id);pub({type:'approval'});return respond(res,200,{resolved:true})}
      const pm=/^\/api\/providers\/([^/]+)\/models$/.exec(path)
      if(pm&&method==='GET')return respond(res,200,(await models(decodeURIComponent(pm[1]))).filter(m=>!m.hidden).map(m=>({id:m.id,name:m.displayName,reasoningEfforts:m.supportedReasoningEfforts.map(e=>e.reasoningEffort),defaultReasoningEffort:m.defaultReasoningEffort})))
      if(path==='/api/providers/codex/login'&&method==='GET'){
        const r=await rpc.call('account/login/start',{type:'chatgpt'});loginId=r.loginId;return respond(res,200,{url:r.authUrl})
      }
      if(path==='/api/providers/codex/device'&&method==='POST'){
        const r=await rpc.call('account/login/start',{type:'chatgptDeviceCode'});loginId=r.loginId;return respond(res,200,{user_code:r.userCode,verification_url:r.verificationUrl})
      }
      if(path==='/api/providers/codex/login/status'&&method==='GET'){
        const r=accountLogin.get(loginId);return respond(res,200,{status:r?(r.success?'connected':'error'):'pending',message:r?.error})
      }
      if(path==='/api/sessions'&&method==='GET')return respond(res,200,(await pages('thread/list',{archived:false})).map(row))
      if(path==='/api/sessions'&&method==='POST'){
        const q=await body(req);if(q.agentId&&q.agentId!=='codex')throw fault('Only stock Codex is available')
        const r=await rpc.call('thread/start',{cwd,model:q.model||null,modelProvider:q.providerId||null,approvalPolicy:'on-request',sandbox:'workspace-write'})
        loaded.set(r.thread.id,r.thread)
        if(q.title){await rpc.call('thread/name/set',{threadId:r.thread.id,name:String(q.title).slice(0,100)});r.thread.name=q.title}
        record('session',r.thread.id);return respond(res,201,row(r.thread))
      }
      const session=/^\/api\/sessions\/([a-zA-Z0-9_-]{1,128})(?:\/(messages|usage|cancel|cancel-status|rename|fork|compact))?$/.exec(path)
      if(session){
        const [,id,action]=session
        if(action==='messages'&&method==='GET')return respond(res,200,transcript((await rpc.call('thread/read',{threadId:id,includeTurns:true})).thread))
        if(action==='usage'&&method==='GET'){const x=usage.get(id);if(!x)throw fault('No live Codex usage receipt',503);return respond(res,200,{totalTokens:x.total.totalTokens,codexUsage:x})}
        if(action==='cancel'&&method==='POST'){const run=runs.get(id);if(!run)return respond(res,200,{cancelled:false});if(!run.turnId)throw fault('Turn is starting',409);await rpc.call('turn/interrupt',{threadId:id,turnId:run.turnId});return respond(res,200,{cancelled:true})}
        if(action==='cancel-status'&&method==='GET')return respond(res,200,{stopped:!runs.has(id)})
        if(action==='rename'&&method==='POST'){const q=await body(req);await rpc.call('thread/name/set',{threadId:id,name:String(q.title??'').slice(0,100)});record('session',id);return respond(res,200,{id})}
        if(action==='compact'&&method==='POST'){
          if(runs.has(id))throw fault('Stop active turn before compacting',409)
          await resume(id)
          await rpc.call('thread/compact/start',{threadId:id})
          return respond(res,202,{accepted:true})
        }
        if(action==='fork'&&method==='POST'){const r=await rpc.call('thread/fork',{threadId:id});loaded.set(r.thread.id,r.thread);record('session',r.thread.id);return respond(res,200,row(r.thread))}
        if(!action&&method==='DELETE'){if(runs.has(id))throw fault('Stop turn first',409);await rpc.call('thread/archive',{threadId:id});loaded.delete(id);record('session',id);return respond(res,200,{archived:true})}
      }
      if(path==='/api/chat'&&method==='POST'){
        const q=await body(req),id=q.sessionId
        if(typeof id!=='string'||!id||typeof q.input!=='string'||!q.input.trim())throw fault('Session and text required')
        if(q.attachmentIds?.length||q.webSearch||q.autoLearning)throw fault('This UI option is not yet mapped to Codex',501)
        if(q.agentId&&q.agentId!=='codex')throw fault('Only stock Codex is available')
        if(runs.has(id))throw fault('Turn is already active',409)
        const run={res,turnId:null,last:null};runs.set(id,run)
        try{
          const t=await resume(id)
          if(q.providerId&&t.modelProvider!==q.providerId)throw fault('Codex thread retains its provider. Create a new thread to change provider.',409)
          const work=q.conversationMode==='agent'&&q.toolsExecutionEnabled===true
          const effort=q.reasoningEffort==='auto'?undefined:q.reasoningEffort||(q.thinking===false?'none':undefined)
          res.writeHead(200,{'content-type':'text/event-stream','cache-control':'no-cache','connection':'keep-alive'});res.write(': connected\n\n')
          const r=await rpc.call('turn/start',{threadId:id,input:[{type:'text',text:q.input,textElements:[]}],...(q.model?{model:q.model}:{}),...(effort?{effort}:{}),approvalPolicy:work?'on-request':'never',sandboxPolicy:work?{type:'workspaceWrite',writableRoots:[cwd],networkAccess:false,excludeTmpdirEnvVar:true,excludeSlashTmp:true}:{type:'readOnly',networkAccess:false}})
          run.turnId=r.turn.id
        }catch(e){runs.delete(id);if(res.headersSent){emit(run,{type:'error',message:e.message});res.end()}else throw e}
        return
      }
      if(path.startsWith('/api/'))throw fault('Not connected to Codex App Server: '+method+' '+path,501)
      if(method!=='GET')throw fault('Method not allowed',405)
      let file=resolve(webRoot,'.'+decodeURIComponent(path))
      if(file!==webRoot&&!file.startsWith(webRoot+sep))throw fault('Forbidden',403)
      if(!(await stat(file).catch(()=>null))?.isFile()){if(extname(path))throw fault('Not found',404);file=resolve(webRoot,'index.html')}
      const data=await readFile(file)
      res.writeHead(200,{'content-type':mime[extname(file)]??'application/octet-stream','x-content-type-options':'nosniff','content-security-policy':"default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https:; connect-src 'self'; object-src 'none'; base-uri 'none'"});res.end(data)
    }catch(e){if(!res.headersSent)respond(res,e.status??502,{error:e.message});else res.end()}
  })
}
