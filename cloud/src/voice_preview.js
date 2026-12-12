import {managedSpeechReady,livekitInferenceToken} from './livekit_inference.js';
import {voicePresets,defaultVoicePreset,publicVoicePresets} from './voice_presets.js';

export async function voicePresetRoute(request,env,user,path){
  if(!user?.id||user.scope!=='app'||user.capability!=='inference')return Response.json({error:'Unauthorized'},{status:403});
  if(!managedSpeechReady(env))return Response.json({error:'Voice service unavailable'},{status:503});
  if(path==='/v1/voice/presets'&&request.method==='GET')return Response.json({revision:'ko-voices/1',default_id:defaultVoicePreset,
    voices:publicVoicePresets()},{headers:{'cache-control':'private, no-cache'}});
  if(path!=='/v1/voice/preview'||request.method!=='POST')return new Response('Not found',{status:404});
  const raw=await request.text();if(raw.length>512)return new Response('Request too large',{status:413});
  let body;try{body=JSON.parse(raw)}catch{return new Response('Invalid request',{status:400})}
  const preset=voicePresets.find(p=>p.id===body?.preset);
  if(!preset||!['ko','en'].includes(body?.language))return new Response('Invalid voice',{status:400});
  const day=new Date().toISOString().slice(0,10);
  const quota=await env.DB.prepare('INSERT INTO free_quota(account_day,used) VALUES(?,1) ON CONFLICT(account_day) DO UPDATE SET used=used+1 WHERE used<60 RETURNING used')
    .bind(user.id+':voice-preview:'+day).first();
  if(!quota)return new Response('Voice preview capacity reached',{status:429});
  try{
    const pcm=await previewPcm(env,preset.voice,body.language,request.signal);
    return new Response(wave(pcm),{headers:{'content-type':'audio/wav','cache-control':'no-store','x-content-type-options':'nosniff'}});
  }catch{return new Response('Voice preview unavailable',{status:502})}
}
async function previewPcm(env,voice,language,signal){
  const response=await fetch('https://agent-gateway.livekit.cloud/v1/tts?model=cartesia%2Fsonic-3',{
    headers:{Upgrade:'websocket',Authorization:'Bearer '+await livekitInferenceToken(env)},
    redirect:'manual',signal:AbortSignal.any([signal,AbortSignal.timeout(6000)])});
  if(response.status!==101||!response.webSocket)throw Error('Voice connection failed');
  const socket=response.webSocket;socket.accept();
  return new Promise((resolve,reject)=>{
    let finished=false,total=0;const chunks=[];
    const end=(error)=>{
      if(finished)return;finished=true;clearTimeout(timer);signal.removeEventListener('abort',abort);
      try{socket.close(1000,'Preview ended')}catch{}
      if(error||total<2400){reject(Error('No usable preview'));return}
      const result=new Uint8Array(total);let offset=0;for(const chunk of chunks){result.set(chunk,offset);offset+=chunk.length}
      resolve(result);
    };
    const abort=()=>end(true);const timer=setTimeout(()=>end(true),12000);
    signal.addEventListener('abort',abort,{once:true});if(signal.aborted){end(true);return}
    socket.addEventListener('message',event=>{
      try{
        if(typeof event.data!=='string'||event.data.length>300000)throw Error('Invalid voice frame');
        const value=JSON.parse(event.data);
        if(value.type==='output_audio'){
          if(typeof value.audio!=='string')throw Error('Missing audio');
          const bytes=Uint8Array.from(atob(value.audio),c=>c.charCodeAt(0));
          total+=bytes.length;if(total>480000||bytes.length%2)throw Error('Preview too large');chunks.push(bytes);
        }else if(value.type==='done')end(false);
        else if(value.type==='error'||value.type==='fallback_activated')end(true);
      }catch{end(true)}
    });
    socket.addEventListener('close',()=>end(true));socket.addEventListener('error',()=>end(true));
    socket.send(JSON.stringify({type:'session.create',model:'cartesia/sonic-3',voice,language,
      sample_rate:'24000',encoding:'pcm_s16le',fallback:{models:[],disable_system_default_fallback:true}}));
    socket.send(JSON.stringify({type:'input_transcript',transcript:language==='ko'?
      '���������������. ������ ��������������� ��������� ������ ������������������.':'Hello. I am here to talk with you and help with your tasks.',
      generation_config:{model:'cartesia/sonic-3',voice,language}}));
    socket.send(JSON.stringify({type:'session.flush'}));
  });
}
function wave(pcm){
  const bytes=new Uint8Array(44+pcm.length),view=new DataView(bytes.buffer);
  const text=(offset,value)=>{for(let i=0;i<value.length;i++)bytes[offset+i]=value.charCodeAt(i)};
  text(0,'RIFF');view.setUint32(4,36+pcm.length,true);text(8,'WAVE');text(12,'fmt ');
  view.setUint32(16,16,true);view.setUint16(20,1,true);view.setUint16(22,1,true);
  view.setUint32(24,24000,true);view.setUint32(28,48000,true);view.setUint16(32,2,true);view.setUint16(34,16,true);
  text(36,'data');view.setUint32(40,pcm.length,true);bytes.set(pcm,44);return bytes;
}
