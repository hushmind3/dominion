// Cloud realtime voice room. LiveKit carries full-duplex media; the hosted
// LiveKit Agents worker does streaming STT/turn detection/LLM/TTS. No PCM is
// stored by this Worker and no local server is required by the Android app.
import {b64url} from './token_crypto.js';
import {voiceBindings,defaultVoicePreset} from './voice_presets.js';
const now=()=>Math.floor(Date.now()/1000);
const reply=(x,status=200)=>new Response(JSON.stringify(x),{status,
  headers:{'content-type':'application/json; charset=utf-8','cache-control':'no-store'}});
const fail=(error,status=400)=>reply({error},status);
const enc=s=>b64url(new TextEncoder().encode(s));
async function jwt(env,payload){
  const header=enc(JSON.stringify({alg:'HS256',typ:'JWT'}));
  const body=enc(JSON.stringify(payload));
  const key=await crypto.subtle.importKey('raw',new TextEncoder().encode(env.LIVEKIT_API_SECRET),
    {name:'HMAC',hash:'SHA-256'},false,['sign']);
  const signature=b64url(await crypto.subtle.sign('HMAC',key,
    new TextEncoder().encode(header+'.'+body)));
  return header+'.'+body+'.'+signature;
}
const configured=env=>typeof env.LIVEKIT_URL==='string'&&/^wss:\/\//.test(env.LIVEKIT_URL)&&
  typeof env.LIVEKIT_API_KEY==='string'&&env.LIVEKIT_API_KEY.length>=8&&
  typeof env.LIVEKIT_API_SECRET==='string'&&env.LIVEKIT_API_SECRET.length>=16;
export async function realtimeRoute(request,env,user){
  if(!user?.id)return fail('Unauthorized',401);
  const path=new URL(request.url).pathname;
  if(path==='/v1/realtime/capabilities'&&request.method==='GET'){
    return reply({enabled:configured(env),video:env.LIVEKIT_VIDEO==='1',
      agent:env.LIVEKIT_AGENT_NAME||'dominion-voice',full_duplex:true});
  }
  if(path!=='/v1/realtime/rooms'||request.method!=='POST')return fail('Not found',404);
  if(!configured(env))return fail('Realtime voice not configured',503);
  const raw=await request.text();if(raw.length>4096)return fail('Request too large',413);
  let value;try{value=JSON.parse(raw)}catch{return fail('Invalid JSON',400)}
  const conversationId=typeof value?.roomId==='string'?value.roomId:'';
  const sessionId=typeof value?.sessionId==='string'?value.sessionId:'';
  const callId=typeof value?.callId==='string'?value.callId:'';
  if(!conversationId||conversationId.length>160||!sessionId||sessionId.length>160||
    !callId||callId.length>160)return fail('Invalid call identity',400);
  const video=value?.video===true&&env.LIVEKIT_VIDEO==='1';
  const room='dominion-voice-'+crypto.randomUUID();
  const identity='mobile-'+crypto.randomUUID().slice(0,18);
  const agentIdentity=env.LIVEKIT_AGENT_NAME||'dominion-voice';
  const admission={sessionId:crypto.randomUUID(),channelEpoch:crypto.randomUUID(),
    nonce:b64url(crypto.getRandomValues(new Uint8Array(32))),mobileIdentity:identity};
  const binding={accountId:user.id,conversationId,sessionId,callId,
    voiceSessionId:admission.sessionId,channelEpoch:admission.channelEpoch,
    admissionNonce:admission.nonce,mobileIdentity:identity,agentIdentity,
    voicePresets:voiceBindings(),voiceDefault:defaultVoicePreset};
  // Only the dispatched worker receives this short-lived, inference-only grant.
  // Never forward the mobile account's reusable login token to a media worker.
  const inferenceGrant=user.scope==='app'&&user.app_session_id?await jwt(env,{
    iss:env.LIVEKIT_API_KEY,sub:user.id,aud:'a4-voice-inference',nbf:now(),exp:now()+3600,
    app_session_id:user.app_session_id,voice_session_id:admission.sessionId
  }):null;
  const exp=now()+3600;
  const token=await jwt(env,{
    iss:env.LIVEKIT_API_KEY,sub:identity,exp,nbf:now(),name:'DOMINION Mobile',
    metadata:JSON.stringify(binding),
    video:{roomJoin:true,room,canPublish:true,canSubscribe:true,canPublishData:true,
      canSubscribeMetrics:false,canUpdateOwnMetadata:false}
  });
  if(env.LIVEKIT_AUTO_DISPATCH!=='1'){
    const serverToken=await jwt(env,{iss:env.LIVEKIT_API_KEY,sub:env.LIVEKIT_API_KEY,
      exp:now()+60,video:{roomAdmin:true,room,roomCreate:true}});
    const http=env.LIVEKIT_URL.replace(/^wss:/,'https:').replace(/^ws:/,'http:').replace(/\/$/,'');
    let dispatched=false;
    try{
      const response=await fetch(http+'/twirp/livekit.AgentDispatchService/CreateDispatch',{
        method:'POST',headers:{authorization:'Bearer '+serverToken,'content-type':'application/json'},
        body:JSON.stringify({room,agent_name:agentIdentity,
          metadata:JSON.stringify({...binding,...(inferenceGrant?{inferenceGrant}:{})})}),
        signal:AbortSignal.timeout(12000)
      });
      dispatched=response.ok;
    }catch{/* explicit failure below */}
    if(!dispatched)return fail('Voice agent dispatch unavailable',503);
  }
  return reply({accountId:user.id,roomId:conversationId,sessionId,callId,agentIdentity,admission,
    videoAllowed:video,media:{room,token,url:env.LIVEKIT_URL,expires_at:exp*1000}},201);
}

const decode=s=>Uint8Array.from(atob(s.replace(/-/g,'+').replace(/_/g,'/')+'='.repeat((4-s.length%4)%4)),c=>c.charCodeAt(0));
export async function voiceInferenceAccount(request,env){
  const token=/^Bearer ([A-Za-z0-9_.-]{1,4096})$/.exec(request.headers.get('authorization')||'')?.[1];
  if(!token||!configured(env))return null;
  try{
    const parts=token.split('.');if(parts.length!==3)return null;
    const header=JSON.parse(new TextDecoder().decode(decode(parts[0])));
    const claims=JSON.parse(new TextDecoder().decode(decode(parts[1])));
    if(header.alg!=='HS256'||claims.iss!==env.LIVEKIT_API_KEY||claims.aud!=='a4-voice-inference'||
      typeof claims.sub!=='string'||claims.sub.length>160||
      typeof claims.app_session_id!=='string'||!/^[A-Za-z0-9_-]{43}$/.test(claims.app_session_id)||
      typeof claims.voice_session_id!=='string'||!/^[a-f0-9-]{36}$/.test(claims.voice_session_id)||
      !Number.isSafeInteger(claims.exp)||claims.exp<=now()||claims.exp>now()+3600||
      !Number.isSafeInteger(claims.nbf)||claims.nbf>now()+30)return null;
    const key=await crypto.subtle.importKey('raw',new TextEncoder().encode(env.LIVEKIT_API_SECRET),
      {name:'HMAC',hash:'SHA-256'},false,['verify']);
    if(!await crypto.subtle.verify('HMAC',key,decode(parts[2]),new TextEncoder().encode(parts[0]+'.'+parts[1])))return null;
    // Logout/revocation remains effective even before this grant expires.
    return await env.DB.prepare("SELECT a.id,a.credits,'app' AS scope,s.id AS app_session_id,s.capability FROM app_sessions s JOIN accounts a ON a.id=s.account_id WHERE s.id=? AND s.account_id=? AND s.app_name='DOMINION Mobile' AND s.capability='inference' AND s.status='approved' AND s.expires_at>?")
      .bind(claims.app_session_id,claims.sub,now()).first();
  }catch{return null;}
}

const voiceTool=(name,description,properties,required=[])=>({type:'function',function:{name,description,
  parameters:{type:'object',properties,required,additionalProperties:false}}});
export const VOICE_TOOLS=[
  voiceTool('delegate_task','Submit explicitly requested work to the same conversation harness.',
    {request:{type:'string',minLength:2,maxLength:4000}},['request']),
  voiceTool('check_work_status','Read recorded work status in the same conversation.',{}),
  voiceTool('search_web','Search current public web or Korean news. Results are source links and snippets, not verified page contents.',
    {query:{type:'string',minLength:2,maxLength:160},source:{type:'string',enum:['web','news']}},['query']),
  voiceTool('read_web_page','Read a public HTTPS source discovered by search or supplied by the user. No login or external writes.',
    {url:{type:'string',minLength:12,maxLength:2000}},['url']),
  voiceTool('instruct_external_call','Send an instruction to the current external phone call.',
    {request:{type:'string',minLength:1,maxLength:500}},['request'])
];

export async function voiceCompletion(request,env,complete){
  const user=await voiceInferenceAccount(request,env);
  if(!user)return fail('Unauthorized',401);
  const raw=await request.text();if(raw.length>60000)return fail('Request too large',413);
  let body;try{body=JSON.parse(raw)}catch{return fail('Invalid JSON',400)}
  if(body?.model!=='dominion/free-auto'||body.native_tools!=null)return fail('Free voice model required',403);
  // Keep model-proposed tools as proposals; the media worker's existing handlers
  // still delegate to the handset, which owns permissions, receipts and execution.
  const names=body.tools?.map?.(t=>t?.function?.name);
  if(body.tools!=null&&(!Array.isArray(names)||names.length>VOICE_TOOLS.length||new Set(names).size!==names.length||
    names.some(n=>!VOICE_TOOLS.some(t=>t.function.name===n))))return fail('Invalid voice tools',400);
  const tools=names?VOICE_TOOLS.filter(t=>names.includes(t.function.name)):[];
  // Reuse the typed harness's app/model capability boundary after historical
  // chat. Prior assistant claims are not the current tool registry.
  // App capabilities remain available even on a turn with tools disabled.
  // This catalog does not add any executable schema to the requested subset.
  const publicTools=VOICE_TOOLS.filter(t=>['search_web','read_web_page'].includes(t.function.name));
  const messages=Array.isArray(body.messages)?body.messages.slice():body.messages;
  if(publicTools.length&&Array.isArray(messages)){
    const current={role:'system',content:'Available public read tools in this app: '+
      publicTools.map(t=>t.function.name+': '+t.function.description).join('; ')+
      '. Tool access is provided by this app, not by the underlying model. A failed lookup means that request failed; it does not mean internet search is unsupported.'};
    const at=messages.findLastIndex(m=>m?.role==='user');
    messages.splice(at<0?messages.length:at,0,current);
  }
  const forwarded=new Request(request,{body:JSON.stringify({...body,tools:undefined,
    messages,max_tokens:Math.min(192,Number.isSafeInteger(body.max_tokens)&&body.max_tokens>0?body.max_tokens:192)})});
  return complete(forwarded,env,user,tools);
}
