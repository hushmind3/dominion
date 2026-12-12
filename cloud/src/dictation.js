// Own adapter for the recovered grant -> native/stream -> final/report lifecycle.
// Provider credentials never leave this Worker. PCM and transcript frames are
// forwarded in memory, never written to D1/KV/logs.
import {hash,randomToken} from './token_crypto.js';
import {managedSpeechReady,livekitInferenceToken} from './livekit_inference.js';
const now=()=>Math.floor(Date.now()/1000);
const json=(value,status=200)=>Response.json(value,{status,headers:{'cache-control':'no-store'}});
const fail=(status,code)=>json({error:code},status);
const validId=value=>typeof value==='string'&&/^[a-f0-9-]{36}$/.test(value);
const outcomes=new Set(['completed','cancelled','no_speech','failed']);
const allowed=user=>user?.scope==='app'&&user.capability==='inference'&&user.app_session_id;
const configured=managedSpeechReady;
function selection(env,nativeAvailable){
  const wanted=env.DICTATION_PROVIDER||'auto';
  if(wanted==='native'||wanted==='auto'&&nativeAvailable)return {provider:'native',transport:'native'};
  if(wanted==='soniox'&&env.DICTATION_EXTERNAL_FREE_CONFIRMED==='1'&&env.SONIOX_API_KEY)
    return {provider:'soniox',transport:'soniox'};
  if(wanted==='deepgram'&&env.DICTATION_TRANSPORT==='direct'&&env.DICTATION_EXTERNAL_FREE_CONFIRMED==='1'&&env.DEEPGRAM_API_KEY)
    return {provider:'deepgram',transport:'deepgram'};
  if(['auto','deepgram'].includes(wanted)&&configured(env))return {provider:'deepgram',transport:'livekit'};
  return null;
}
async function reserve(env,key,limit){
  return Boolean(await env.DB.prepare('INSERT INTO free_quota(account_day,used) VALUES(?,1) ON CONFLICT(account_day) DO UPDATE SET used=used+1 WHERE used<? RETURNING used').bind(key,limit).first());
}
async function release(env,key){await env.DB.prepare('UPDATE free_quota SET used=MAX(0,used-1) WHERE account_day=?').bind(key).run()}
async function session(env,id,token){
  return env.DB.prepare("SELECT d.* FROM dictation_sessions d JOIN app_sessions s ON s.id=d.app_session_id AND s.account_id=d.account_id WHERE d.id=? AND d.token_hash=? AND s.app_name='DOMINION Mobile' AND s.capability='inference' AND s.status='approved' AND s.expires_at>?")
    .bind(id,await hash(token),now()).first();
}
export async function dictationRoute(request,env,user,path){
  if(!allowed(user))return fail(403,'Dictation permission required');
  if(path==='/v1/voice/dictation/sessions'&&request.method==='POST'){
    const raw=await request.text();if(raw.length>1024)return fail(413,'Request too large');
    let body;try{body=JSON.parse(raw)}catch{return fail(400,'Invalid request')}
    if(!['ko','en'].includes(body?.language_hint)||typeof body.native_available!=='boolean')return fail(400,'Invalid dictation options');
    const adapter=selection(env,body.native_available);
    if(!adapter)return fail(503,'Dictation recognition not configured');
    if(adapter.provider==='native'&&!body.native_available)return fail(503,'Native recognition unavailable');
    if(adapter.provider!=='native'){
      const day=new Date().toISOString().slice(0,10);
      if(!await reserve(env,'dictation:account:'+user.id+':'+day,200))return fail(429,'Dictation capacity reached');
      if(!await reserve(env,'dictation:project:'+day,1000))return fail(429,'Dictation capacity reached');
    }
    const id=crypto.randomUUID(),token=randomToken(),expires=now()+90;
    await env.DB.prepare('INSERT INTO dictation_sessions(id,account_id,app_session_id,token_hash,provider,transport,language,sample_rate,max_seconds,created_at,expires_at) VALUES(?,?,?,?,?,?,?,?,?,?,?)')
      .bind(id,user.id,user.app_session_id,await hash(token),adapter.provider,adapter.transport,body.language_hint,16000,20,now(),expires).run();
    return json({session_id:id,provider:adapter.provider,max_seconds:20,session_token:token,sample_rate:16000,
      expires_at:expires*1000,connection:adapter.provider==='native'?null:{protocol:'a4-dictation/v1',
        url:new URL(request.url).origin.replace(/^https:/,'wss:')+'/v1/voice/dictation/stream/'+id}},201);
  }
  const id=path.match(/^\/v1\/voice\/dictation\/sessions\/([a-f0-9-]{36})$/)?.[1];
  if(!id||request.method!=='PUT')return fail(404,'Not found');
  const raw=await request.text();if(raw.length>1024)return fail(413,'Request too large');
  let body;try{body=JSON.parse(raw)}catch{return fail(400,'Invalid report')}
  if(typeof body.session_token!=='string'||!outcomes.has(body.outcome)||
    !Number.isFinite(body.stream_seconds)||body.stream_seconds<0||body.stream_seconds>20)return fail(400,'Invalid report');
  const row=await session(env,id,body.session_token);
  if(!row||row.account_id!==user.id||row.app_session_id!==user.app_session_id)return fail(403,'Invalid session');
  await env.DB.prepare("UPDATE dictation_sessions SET state='ended',outcome=?,stream_seconds=? WHERE id=? AND state!='ended'")
    .bind(body.outcome,body.stream_seconds,id).run();
  return json({status:'ended'});
}

// Explicit transport registry: selection cannot be controlled by a model, URL or
// handset. Direct providers require separate operator-confirmed free policy.
async function upstream(env,row){
  let url,headers,initial=null;
  if(row.transport==='livekit'){
    if(!configured(env))throw Error('Speech policy unavailable');
    url='https://agent-gateway.livekit.cloud/v1/stt?model=deepgram%2Fnova-3';
    headers={Authorization:'Bearer '+await livekitInferenceToken(env)};
    initial={type:'session.create',model:'deepgram/nova-3',settings:{sample_rate:'16000',encoding:'pcm_s16le',
      language:row.language,extra:{interim_results:true,punctuate:true}}};
  }else if(row.transport==='deepgram'){
    if(env.DICTATION_EXTERNAL_FREE_CONFIRMED!=='1'||!env.DEEPGRAM_API_KEY)throw Error('Speech policy unavailable');
    url='https://api.deepgram.com/v1/listen?model=nova-3&encoding=linear16&sample_rate=16000&channels=1&interim_results=true&punctuate=true&mip_opt_out=true&language='+row.language;
    headers={Authorization:'Token '+env.DEEPGRAM_API_KEY};
  }else if(row.transport==='soniox'){
    if(env.DICTATION_EXTERNAL_FREE_CONFIRMED!=='1'||!env.SONIOX_API_KEY)throw Error('Speech policy unavailable');
    url='https://stt-rt.soniox.com/transcribe-websocket';headers={Authorization:'Bearer '+env.SONIOX_API_KEY};
    initial={model:'stt-rt-v6',audio_format:'pcm_s16le',sample_rate:16000,num_channels:1,language_hints:[row.language]};
  }else throw Error('Invalid speech transport');
  const response=await fetch(url,{headers:{...headers,Upgrade:'websocket'},redirect:'manual',signal:AbortSignal.timeout(6000)});
  if(response.status!==101||!response.webSocket)throw Error('Speech connection unavailable');
  const ws=response.webSocket;ws.accept();if(initial)ws.send(JSON.stringify(initial));
  return ws;
}
export function dictationEvents(transport,value){
  if(value?.type==='error'||value?.type==='Error'||value?.error_code)
    return [{type:'error',retryable:[429,500,502,503].includes(Number(value.error_code||value.code))}];
  if(transport==='livekit'){
    if(['interim_transcript','final_transcript'].includes(value.type))return [{type:'transcript',text:value.transcript||'',
      is_final:value.type==='final_transcript',end_seconds:Number(value.start||0)+Number(value.duration||0)}];
    if(value.type==='session.closed'||value.type==='session.finalized')return [{type:'finished'}];
  }else if(transport==='deepgram'){
    if(value.type==='Results')return [{type:'transcript',text:value.channel?.alternatives?.[0]?.transcript||'',
      is_final:value.is_final===true,end_seconds:Number(value.start||0)+Number(value.duration||0)}];
    if(value.type==='Metadata')return [{type:'finished'}];
  }else if(transport==='soniox'){
    const tokens=Array.isArray(value.tokens)?value.tokens:[];
    const result=[];
    const text=final=>tokens.filter(t=>t?.is_final===final&&typeof t.text==='string'&&!['<end>','<fin>'].includes(t.text)).map(t=>t.text).join('');
    if(tokens.some(t=>t?.is_final===true)||Number.isFinite(value.final_audio_proc_ms))result.push({type:'transcript',text:text(true),is_final:true,end_seconds:Number(value.final_audio_proc_ms||0)/1000});
    if(tokens.some(t=>t?.is_final===false))result.push({type:'transcript',text:text(false),is_final:false,end_seconds:Number(value.total_audio_proc_ms||0)/1000});
    if(value.finished===true)result.push({type:'finished'});
    return result;
  }
  return [];
}
export async function dictationStream(request,env,path,ctx){
  const id=path.match(/^\/v1\/voice\/dictation\/stream\/([a-f0-9-]{36})$/)?.[1];
  const token=/^Bearer dict_([A-Za-z0-9_-]{43})$/.exec(request.headers.get('authorization')||'')?.[1];
  if(!validId(id)||!token||request.headers.get('upgrade')?.toLowerCase()!=='websocket')return fail(400,'Invalid dictation connection');
  const row=await session(env,id,token);
  if(!row||row.expires_at<=now()||row.state==='ended'||row.provider==='native')return fail(403,'Dictation session unavailable');
  const lease=crypto.randomUUID();
  const claimed=await env.DB.prepare("UPDATE dictation_sessions SET lease_id=?,lease_until=?,attempts=attempts+1 WHERE id=? AND state='issued' AND (lease_id IS NULL OR lease_until<?) AND attempts<6 RETURNING id")
    .bind(lease,row.expires_at,id,now()).first();
  if(!claimed)return fail(409,'Dictation session busy');
  // Count live sockets from persisted leases; crashed sockets expire with their
  // short grant instead of leaking a mutable global semaphore forever.
  const active=await env.DB.prepare("SELECT COUNT(*) AS count FROM dictation_sessions WHERE lease_id IS NOT NULL AND lease_until>? AND state!='ended'").bind(now()).first();
  if(Number(active?.count)>4){
    await env.DB.prepare('UPDATE dictation_sessions SET lease_id=NULL,lease_until=0 WHERE id=? AND lease_id=?').bind(id,lease).run();
    return fail(429,'Dictation concurrency reached');
  }
  let remote;
  try{remote=await upstream(env,row)}catch{
    await env.DB.prepare('UPDATE dictation_sessions SET lease_id=NULL,lease_until=0 WHERE id=? AND lease_id=?').bind(id,lease).run();
    return fail(503,'Dictation provider unavailable');
  }
  const pair=new WebSocketPair(),front=pair[1];front.accept();
  let closed=false,base=null,received=0,uploaded=Number(row.uploaded_samples),finishing=false;
  let finalizeTimer,authTimer,hadFinal=false;let lastAudio=Date.now();
  const send=value=>{if(!closed)front.send(JSON.stringify(value))};
  const cleanup=(code=1000)=>{
    if(closed)return;closed=true;clearTimeout(finalizeTimer);clearInterval(authTimer);
    try{front.close(code,'Dictation ended')}catch{}try{remote.close(1000,'Dictation ended')}catch{}
    ctx.waitUntil(env.DB.prepare('UPDATE dictation_sessions SET lease_id=NULL,lease_until=0,uploaded_samples=?,max_received_samples=MAX(max_received_samples,?) WHERE id=? AND lease_id=?')
      .bind(uploaded,(base||0)+received,id,lease).run());
  };
  const done=()=>{send({type:'finished'});cleanup()};
  const problem=retryable=>{send({type:'error',retryable});cleanup(1011)};
  front.addEventListener('message',event=>{
    if(closed)return;
    try{
      if(typeof event.data==='string'){
        if(event.data.length>1024)throw Error('Control too large');
        const value=JSON.parse(event.data);
        if(value.type==='start'&&base===null){
          if(!Number.isSafeInteger(value.offset_samples)||value.offset_samples<0||value.offset_samples>row.max_received_samples)throw Error('Invalid coverage');
          base=value.offset_samples;send({type:'ready'});
        }else if(value.type==='finish'&&base!==null&&!finishing){
          finishing=true;
          remote.send(row.transport==='livekit'?JSON.stringify({type:'session.finalize'}):row.transport==='deepgram'?JSON.stringify({type:'CloseStream'}):'');
          // Managed STT finalize flushes a turn; it need not close the socket.
          // Match the SDK's three-second final-transcript inactivity boundary.
          finalizeTimer=setTimeout(row.transport==='livekit'&&hadFinal?done:()=>problem(true),
            row.transport==='livekit'&&hadFinal?3000:5000);
        }else if(value.type==='keepalive'&&base!==null){
          if(row.transport==='deepgram')remote.send(JSON.stringify({type:'KeepAlive'}));
          if(row.transport==='soniox')remote.send(JSON.stringify({type:'keepalive'}));
          send({type:'alive'});
        }else throw Error('Invalid control');
      }else{
        const bytes=new Uint8Array(event.data);
        if(base===null||finishing||bytes.length<2||bytes.length>3200||bytes.length%2)throw Error('Invalid audio');
        received+=bytes.length/2;uploaded+=bytes.length/2;lastAudio=Date.now();
        if(base+received>row.max_seconds*row.sample_rate||uploaded>2*row.max_seconds*row.sample_rate)throw Error('Audio budget exceeded');
        if(row.transport==='livekit')remote.send(JSON.stringify({type:'input_audio',audio:b64Plain(bytes)}));
        else remote.send(bytes);
      }
    }catch{problem(false)}
  });
  remote.addEventListener('message',event=>{
    if(closed||typeof event.data!=='string')return;
    try{
      if(event.data.length>32000)throw Error('Provider frame too large');
      for(const value of dictationEvents(row.transport,JSON.parse(event.data))){
        if(value.type==='error'){problem(value.retryable);return}
        if(value.type==='finished'){if(finishing)done();return}
        if(base===null)continue;
        if(typeof value.text!=='string'||value.text.length>5000||!Number.isFinite(value.end_seconds)||value.end_seconds<0)throw Error('Invalid transcript');
        if(row.transport==='livekit'&&value.is_final){
          hadFinal=true;
          if(finishing){clearTimeout(finalizeTimer);finalizeTimer=setTimeout(done,3000)}
        }
        send({type:'transcript',text:value.text,is_final:value.is_final,
          join:row.transport==='soniox'?'exact':'space',
          end_sample:Math.min(base+received,base+Math.floor(value.end_seconds*row.sample_rate))});
      }
    }catch{problem(false)}
  });
  front.addEventListener('close',()=>cleanup());front.addEventListener('error',()=>cleanup(1011));
  remote.addEventListener('close',()=>{if(!closed)problem(true)});
  remote.addEventListener('error',()=>problem(true));
  let checking=false;
  authTimer=setInterval(()=>{
    if(closed||checking)return;
    if(now()>=row.expires_at||Date.now()-lastAudio>12000){problem(false);return}
    checking=true;
    ctx.waitUntil(session(env,id,token).then(current=>{if(!current||current.state==='ended'||current.lease_id!==lease)problem(false)})
      .catch(()=>problem(false)).finally(()=>{checking=false}));
  },3000);
  return new Response(null,{status:101,webSocket:pair[0]});
}
function b64Plain(bytes){let value='';for(let i=0;i<bytes.length;i++)value+=String.fromCharCode(bytes[i]);return btoa(value)}
