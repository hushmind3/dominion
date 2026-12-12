import {b64url} from './token_crypto.js';
const now=()=>Math.floor(Date.now()/1000);
const scopeBase='https://www.googleapis.com/auth/';
const services={gmail:{name:'Gmail',scope:scopeBase+'gmail.readonly'},
  google_calendar:{name:'Google ���������',scope:scopeBase+'calendar.events.readonly'},
  google_drive:{name:'Google ������������',scope:scopeBase+'drive.metadata.readonly'}};
const json=(body,status=200)=>Response.json(body,{status,headers:{'cache-control':'no-store'}});
const fail=(status,error)=>json({error},status);
const allowed=user=>user?.id&&user.scope==='app'&&user.capability==='inference'&&user.app_session_id;
const ready=env=>Boolean(env.GOOGLE_CLIENT_ID&&env.GOOGLE_CLIENT_SECRET&&(env.BROWSER_SESSION_KEY||env.AGENT_ENCRYPTION_KEY));
const decode=value=>Uint8Array.from(atob(value.replace(/-/g,'+').replace(/_/g,'/')+'='.repeat((4-value.length%4)%4)),c=>c.charCodeAt(0));
async function encryptionKey(env){
  const secret=env.BROWSER_SESSION_KEY||env.AGENT_ENCRYPTION_KEY;
  if(typeof secret!=='string')throw Error('Account connection unavailable');
  const bytes=Uint8Array.from(atob(secret),c=>c.charCodeAt(0));
  if(bytes.length!==32)throw Error('Account connection unavailable');
  return crypto.subtle.importKey('raw',bytes,'AES-GCM',false,['encrypt','decrypt']);
}
const aad=(account,service,subject)=>new TextEncoder().encode('a4:service:'+account+':'+service+':'+subject);
async function seal(env,account,service,subject,value){
  const iv=crypto.getRandomValues(new Uint8Array(12));
  const sealed=await crypto.subtle.encrypt({name:'AES-GCM',iv,additionalData:aad(account,service,subject)},
    await encryptionKey(env),new TextEncoder().encode(JSON.stringify(value)));
  return b64url(iv)+'.'+b64url(sealed);
}
async function open(env,row){
  const parts=row.credential_enc.split('.');if(parts.length!==2)throw Error('Invalid account connection');
  return JSON.parse(new TextDecoder().decode(await crypto.subtle.decrypt({name:'AES-GCM',iv:decode(parts[0]),
    additionalData:aad(row.account_id,row.service,row.subject)},await encryptionKey(env),decode(parts[1]))));
}
function metadata(row,configured){
  return {service:row.service,name:services[row.service]?.name||row.service,configured,
    connected:row.state==='active'&&(row.expires_at>now()+30||row.has_refresh===1),
    account:row.display_name,scopes:JSON.parse(row.scopes),updated_at:row.updated_at};
}
export async function serviceConnectionRoute(request,env,user,path,verifyGoogle){
  if(!allowed(user))return fail(403,'Account connection permission required');
  if(path==='/v1/connections'&&request.method==='GET'){
    const rows=(await env.DB.prepare('SELECT service,display_name,scopes,has_refresh,expires_at,state,updated_at FROM service_connections WHERE account_id=?').bind(user.id).all()).results||[];
    return json({services:Object.entries(services).map(([service,definition])=>{
      const row=rows.find(r=>r.service===service);
      return row?metadata(row,ready(env)):{service,name:definition.name,configured:ready(env),connected:false,scopes:[]};
    })});
  }
  if(path==='/v1/connections/google/requests'&&request.method==='POST'){
    if(!ready(env))return fail(503,'Account connection temporarily unavailable');
    const raw=await request.text();if(raw.length>512)return fail(413,'Request too large');
    let body;try{body=JSON.parse(raw)}catch{return fail(400,'Invalid request')}
    const definition=Object.hasOwn(services,body?.service)?services[body.service]:null;
    if(!definition)return fail(400,'Unsupported service');
    const existing=await env.DB.prepare('SELECT * FROM service_connections WHERE account_id=? AND service=?').bind(user.id,body.service).first();
    if(existing&&metadata(existing,true).connected)return json({status:'connected',service:body.service});
    const id=crypto.randomUUID();
    await env.DB.prepare('INSERT INTO service_connection_requests(id,account_id,app_session_id,service,state,expires_at,created_at) VALUES(?,?,?,?,?,?,?)')
      .bind(id,user.id,user.app_session_id,body.service,'pending',now()+300,now()).run();
    return json({status:'pending',id,service:body.service,client_id:env.GOOGLE_CLIENT_ID,
      scopes:['openid','email',definition.scope],force_consent:!existing||existing.state!=='active'||existing.has_refresh!==1,expires_at:(now()+300)*1000},201);
  }
  const finish=path.match(/^\/v1\/connections\/google\/requests\/([a-f0-9-]{36})$/);
  if(finish&&request.method==='POST'){
    if(!ready(env))return fail(503,'Account connection temporarily unavailable');
    const raw=await request.text();if(raw.length>5000)return fail(413,'Request too large');
    let body;try{body=JSON.parse(raw)}catch{return fail(400,'Invalid request')}
    if(typeof body.code!=='string'||body.code.length<8||body.code.length>4096)return fail(400,'Invalid authorization result');
    const pending=await env.DB.prepare("UPDATE service_connection_requests SET state='exchanging' WHERE id=? AND account_id=? AND app_session_id=? AND state='pending' AND expires_at>? RETURNING service")
      .bind(finish[1],user.id,user.app_session_id,now()).first();
    if(!pending)return fail(409,'Authorization request expired or already handled');
    try{
      const response=await fetch('https://oauth2.googleapis.com/token',{method:'POST',redirect:'manual',
        headers:{'content-type':'application/x-www-form-urlencoded'},signal:AbortSignal.timeout(12000),
        body:new URLSearchParams({grant_type:'authorization_code',code:body.code,client_id:env.GOOGLE_CLIENT_ID,
          client_secret:env.GOOGLE_CLIENT_SECRET,redirect_uri:''})});
      if(!response.ok)throw Error('Authorization exchange failed');
      const token=await response.json();
      if(typeof token.id_token!=='string'||typeof token.access_token!=='string'||token.access_token.length>8192||
        !Number.isFinite(token.expires_in)||token.expires_in<30||token.expires_in>7200)throw Error('Invalid credentials');
      const identity=await verifyGoogle(token.id_token,env);
      const scopes=typeof token.scope==='string'?token.scope.split(/\s+/):[];
      if(!scopes.includes(services[pending.service].scope))throw Error('Requested permission was not granted');
      const previous=await env.DB.prepare('SELECT * FROM service_connections WHERE account_id=? AND service=?')
        .bind(user.id,pending.service).first();
      let refresh=typeof token.refresh_token==='string'?token.refresh_token:'';
      if(!refresh&&previous?.subject===identity.sub&&previous.state==='active'&&previous.credential_enc)
        refresh=(await open(env,previous)).refresh_token||'';
      if(refresh.length>8192)throw Error('Invalid credentials');
      const expires=now()+token.expires_in;
      const stillAuthorized=await env.DB.prepare("SELECT id FROM app_sessions WHERE id=? AND account_id=? AND status='approved' AND capability='inference' AND expires_at>?")
        .bind(user.app_session_id,user.id,now()).first();
      if(!stillAuthorized)throw Error('Account session changed');
      const encrypted=await seal(env,user.id,pending.service,identity.sub,{access_token:token.access_token,refresh_token:refresh});
      const display=typeof identity.email==='string'?identity.email.slice(0,320):services[pending.service].name;
      await env.DB.batch([
        env.DB.prepare("INSERT INTO service_connections(account_id,service,subject,display_name,scopes,credential_enc,has_refresh,expires_at,state,updated_at) VALUES(?,?,?,?,?,?,?,?,?,?) ON CONFLICT(account_id,service) DO UPDATE SET subject=excluded.subject,display_name=excluded.display_name,scopes=excluded.scopes,credential_enc=excluded.credential_enc,has_refresh=excluded.has_refresh,expires_at=excluded.expires_at,state=excluded.state,updated_at=excluded.updated_at")
          .bind(user.id,pending.service,identity.sub,display,JSON.stringify(scopes),encrypted,refresh?1:0,expires,'active',now()),
        env.DB.prepare("UPDATE service_connection_requests SET state='done' WHERE id=?").bind(finish[1])
      ]);
      return json({status:'connected',service:pending.service});
    }catch{
      await env.DB.prepare("UPDATE service_connection_requests SET state='failed' WHERE id=?").bind(finish[1]).run();
      return fail(502,'Account permission could not be confirmed');
    }
  }
  const disconnect=path.match(/^\/v1\/connections\/([a-z_]+)$/);
  if(disconnect&&request.method==='DELETE'&&Object.hasOwn(services,disconnect[1])){
    // User-requested local disconnect only. Do not revoke unrelated Google scopes.
    await env.DB.prepare("UPDATE service_connections SET state='disconnected',credential_enc='',has_refresh=0,updated_at=? WHERE account_id=? AND service=?")
      .bind(now(),user.id,disconnect[1]).run();
    return json({status:'disconnected'});
  }
  if(path==='/v1/connections/read'&&request.method==='POST')return serviceRead(request,env,user);
  return fail(404,'Not found');
}
async function accessToken(env,user,service){
  const row=await env.DB.prepare("SELECT * FROM service_connections WHERE account_id=? AND service=? AND state='active'").bind(user.id,service).first();
  if(!row)return null;
  const credential=await open(env,row);
  if(row.expires_at>now()+30)return {token:credential.access_token,version:row.credential_enc};
  if(!credential.refresh_token)return null;
  const response=await fetch('https://oauth2.googleapis.com/token',{method:'POST',redirect:'manual',
    headers:{'content-type':'application/x-www-form-urlencoded'},signal:AbortSignal.timeout(12000),
    body:new URLSearchParams({grant_type:'refresh_token',refresh_token:credential.refresh_token,
      client_id:env.GOOGLE_CLIENT_ID,client_secret:env.GOOGLE_CLIENT_SECRET})});
  if(!response.ok){
    if(response.status===400){const error=await response.json().catch(()=>({}));
      if(error.error==='invalid_grant'){
        await env.DB.prepare("UPDATE service_connections SET state='reauth' WHERE account_id=? AND service=? AND credential_enc=?")
          .bind(user.id,service,row.credential_enc).run();return null;
      }}
    throw Error('Service temporarily unavailable');
  }
  const token=await response.json();
  if(typeof token.access_token!=='string'||token.access_token.length>8192||!Number.isFinite(token.expires_in)||token.expires_in<30||token.expires_in>7200)throw Error('Invalid credentials');
  const encrypted=await seal(env,user.id,service,row.subject,{access_token:token.access_token,refresh_token:credential.refresh_token});
  const saved=await env.DB.prepare('UPDATE service_connections SET credential_enc=?,expires_at=?,updated_at=? WHERE account_id=? AND service=? AND state=\'active\' AND credential_enc=? RETURNING service')
    .bind(encrypted,now()+token.expires_in,now(),user.id,service,row.credential_enc).first();
  if(!saved){
    const current=await env.DB.prepare("SELECT * FROM service_connections WHERE account_id=? AND service=? AND state='active' AND expires_at>?")
      .bind(user.id,service,now()+30).first();
    if(current)return {token:(await open(env,current)).access_token,version:current.credential_enc};
    throw Error('Connection changed during refresh');
  }
  return {token:token.access_token,version:encrypted};
}
async function serviceRead(request,env,user){
  const raw=await request.text();if(raw.length>1500)return fail(413,'Request too large');
  let body;try{body=JSON.parse(raw)}catch{return fail(400,'Invalid request')}
  if(!Object.hasOwn(services,body?.service)||typeof body.query!=='string'||body.query.length>300)return fail(400,'Invalid service query');
  let token;try{token=await accessToken(env,user,body.service)}catch{return fail(503,'Connected service temporarily unavailable')}
  if(!token)return json({status:'authentication_required',service:body.service},409);
  const headers={Authorization:'Bearer '+token.token};
  const signal=AbortSignal.any([request.signal,AbortSignal.timeout(18000)]);
  async function read(url){
    const response=await fetch(url,{headers,redirect:'manual',signal});
    if(response.status===401){await env.DB.prepare("UPDATE service_connections SET state='reauth' WHERE account_id=? AND service=? AND credential_enc=?")
      .bind(user.id,body.service,token.version).run();throw Error('Account permission expired');}
    if(!response.ok)throw Error('Service read failed');
    const text=await response.text();if(text.length>500000)throw Error('Service response too large');return JSON.parse(text);
  }
  try{
    let result;
    if(body.service==='google_calendar'){
      const params=new URLSearchParams({maxResults:'8',singleEvents:'true',orderBy:'startTime',timeMin:new Date().toISOString()});
      if(body.query)params.set('q',body.query);
      const data=await read('https://www.googleapis.com/calendar/v3/calendars/primary/events?'+params);
      result=(data.items||[]).map(e=>({title:String(e.summary||'').slice(0,160),start:e.start,end:e.end,url:e.htmlLink}));
    }else if(body.service==='google_drive'){
      const params=new URLSearchParams({pageSize:'8',fields:'files(id,name,mimeType,modifiedTime,webViewLink)',q:'trashed = false'});
      if(body.query)params.set('q',"trashed = false and name contains '"+body.query.replace(/\\/g,'\\\\').replace(/'/g,"\\'")+"'");
      result=(await read('https://www.googleapis.com/drive/v3/files?'+params)).files||[];
    }else{
      const params=new URLSearchParams({maxResults:'5',q:body.query||'in:inbox'});
      const data=await read('https://gmail.googleapis.com/gmail/v1/users/me/messages?'+params);
      result=[];
      for(const message of (data.messages||[]).slice(0,5)){
        if(!/^[A-Za-z0-9_-]{1,100}$/.test(message.id))continue;
        const mail=await read('https://gmail.googleapis.com/gmail/v1/users/me/messages/'+message.id+'?format=metadata&metadataHeaders=Subject&metadataHeaders=From&metadataHeaders=Date');
        const fields=Object.fromEntries((mail.payload?.headers||[]).map(h=>[String(h.name).toLowerCase(),String(h.value).slice(0,300)]));
        if(/verification|one.time|security.code|password|sign.?in|login|������������|������.������|������������|���������|(?:^|\D)\d{4,8}(?:\D|$)/i.test(fields.subject||''))continue;
        result.push({id:message.id,subject:fields.subject,from:fields.from,date:fields.date});
      }
    }
    return json({status:'completed',service:body.service,observed_at:new Date().toISOString(),result});
  }catch{return fail(502,'Connected service could not be read')}
}
