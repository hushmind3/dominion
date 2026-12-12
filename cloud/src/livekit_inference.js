import {b64url} from './token_crypto.js';

// Confirmed Build hard cap is an operator prerequisite; never enable an upgrade.
export const managedSpeechReady=env=>env.LIVEKIT_SPEECH_FREE_CONFIRMED==='1'&&
  typeof env.LIVEKIT_API_KEY==='string'&&env.LIVEKIT_API_KEY.length>=8&&
  typeof env.LIVEKIT_API_SECRET==='string'&&env.LIVEKIT_API_SECRET.length>=16;
export async function livekitInferenceToken(env){
  if(!managedSpeechReady(env))throw Error('Managed speech policy unavailable');
  const now=Math.floor(Date.now()/1000);
  const enc=value=>b64url(new TextEncoder().encode(JSON.stringify(value)));
  const unsigned=enc({alg:'HS256',typ:'JWT'})+'.'+enc({iss:env.LIVEKIT_API_KEY,sub:'agent',
    nbf:now,exp:now+90,inference:{perform:true}});
  const key=await crypto.subtle.importKey('raw',new TextEncoder().encode(env.LIVEKIT_API_SECRET),{name:'HMAC',hash:'SHA-256'},false,['sign']);
  return unsigned+'.'+b64url(await crypto.subtle.sign('HMAC',key,new TextEncoder().encode(unsigned)));
}
