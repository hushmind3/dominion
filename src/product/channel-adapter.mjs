// Port of branch2 2a3ce003 src/engine/addons/channel_adapter.rs.
// Native transport adapters. A successful remote message id is required; no blind retries.
import {bidirectional,botRequest,verifyBot,userIds} from './channel-inbound.mjs'
import {randomUUID} from 'node:crypto'
import {readdirSync,readFileSync} from 'node:fs'
const definitions={
 discord:['guildId','channelId'],telegram:['chatId'],slack:['channelId'],matrix:['homeserver','userId','channelId'],whatsapp:['phoneNumberId','graphVersion','chatId'],line:['chatId'],zulip:['site','email','channelId'],mattermost:['baseUrl','channelId'],signal:['bridgeUrl','phoneNumber','chatId'],
}
export const supports=kind=>Object.hasOwn(definitions,kind)
export const required=kind=>definitions[kind]||[]
const fail=(status,message)=>{throw Object.assign(Error(message),{status})}
const text=(config,key)=>typeof config[key]==='string'?config[key].trim():''
const take=(s,n)=>Array.from(s).slice(0,n).join('')
export const chunkLimit=kind=>({discord:2000,telegram:4000,slack:3900,matrix:30000,whatsapp:4096,line:5000,zulip:9000,mattermost:16000,signal:3000})[kind]||3000
export function channelCatalog(){
 const dir=new URL('../../assets/channels/',import.meta.url)
 return readdirSync(dir,{withFileTypes:true}).filter(d=>d.isDirectory()).flatMap(d=>{try{
  const m=JSON.parse(readFileSync(new URL(d.name+'/manifest.json',dir),'utf8')),available=supports(m.id)
  if(!available)return [{...m,available:false,status:'unavailable'}]
  if(bidirectional(m.id))return [{...m,available:true,status:'available',requiresRoom:true,requiresPublicUrl:false,description:'DOMINION Node.js 봇 메시지 수신·응답',features:['텍스트 수신','그룹 대화','응답 전송'],fields:[...m.fields.filter(f=>!['roomId','allowedBotIds','allowedUserIds'].includes(f.key)),{key:'allowedUserIds',type:'text',label:'허용 사용자 ID (쉼표 구분)',required:true}],instructions:['공식 봇 토큰을 등록하고 그룹 대화와 허용 사용자 ID를 지정하세요.','Discord는 Message Content Intent 및 채널 읽기·쓰기 권한이 필요합니다.','활성화 시점 이후의 사람 메시지만 수신합니다. 봇 발언은 무시합니다.']}]
  const fields=[{key:'token',type:'secret',label:m.id==='zulip'?'Zulip API 키':m.id==='signal'?'브리지 토큰':'액세스 토큰',required:m.id!=='signal'},...required(m.id).map(key=>({...m.fields?.find(f=>f.key===key)||{key,label:key==='channelId'?'전송할 채널 또는 방 ID':key==='chatId'?'받는 사람 ID 또는 전화번호':key,type:'text'},required:true})),...(m.id==='zulip'?[{key:'topic',label:'전송할 주제',type:'text',placeholder:'DOMINION'}]:[])]
  return [{...m,fields,available:true,status:'available',mode:'outbound',description:'DOMINION 회의실 메시지를 지정한 대상으로 보냅니다.',features:['메시지 보내기'],instructions:['전송할 대상과 DOMINION 회의실을 선택하세요.'],requiresPublicUrl:false,requiresRoom:true}]
 }catch{return []}}).sort((a,b)=>(a.category||'').localeCompare(b.category||'')||(a.name||'').localeCompare(b.name||''))
}
function base(value){
 let u;try{u=new URL(value)}catch{fail(400,'유효한 서버 URL 필요')}
 if(u.username||u.password||u.search||u.hash||!(u.protocol==='https:'||u.protocol==='http:'&&['localhost','127.0.0.1','[::1]'].includes(u.hostname)))fail(400,'HTTPS 또는 로컬 HTTP 서버 주소를 사용하세요.')
 return u.href.replace(/\/+$/,'')
}
export function validateChannel(c,token){
 if(!supports(c.kind))fail(400,'지원하지 않는 채널입니다.')
 const missing=[...required(c.kind),'roomId'].filter(k=>!text(c,k))
 if(c.kind!=='signal'&&!token)missing.push('token')
 if(bidirectional(c.kind)&&!userIds(c.allowedUserIds).length)missing.push('allowedUserIds')
 if(c.kind==='discord'&&['guildId','channelId'].some(k=>text(c,k)&&!/^\d{1,20}$/.test(c[k])))fail(400,'Discord ID 형식 오류')
 if(c.kind==='telegram'&&text(c,'chatId')&&!/^-?\d{1,16}$/.test(c.chatId))fail(400,'Telegram Chat ID 형식 오류')
 for(const key of ['homeserver','site','baseUrl','bridgeUrl'])if(text(c,key))base(c[key])
 if(c.kind==='whatsapp'&&text(c,'graphVersion')&&!/^v\d+\.\d+$/.test(c.graphVersion))fail(400,'Graph API 버전 형식 오류')
 return missing
}
async function request(url,token,{method='GET',body,basic,fetcher=fetch}={}){
 const headers={accept:'application/json',...(token?{authorization:basic?'Basic '+Buffer.from(basic+':'+token).toString('base64'):'Bearer '+token}:{}),...(body?{'content-type':'application/json'}:{})}
 let r
 try{r=await fetcher(url,{method,headers,...(body?{body:JSON.stringify(body)}:{}),redirect:'error',signal:AbortSignal.timeout(20000)})}catch{throw Error('메신저 연결 실패 또는 전송 결과 불명')}
 if(!r.ok){await r.body?.cancel().catch(()=>{});throw Error('메신저 HTTP '+r.status)}
 if(Number(r.headers.get('content-length'))>262144){await r.body?.cancel().catch(()=>{});throw Error('메신저 응답 크기 제한')}
 let size=0;const chunks=[]
 if(r.body)for await(const chunk of r.body){size+=chunk.length;if(size>262144)throw Error('메신저 응답 크기 제한');chunks.push(chunk)}
 let d;try{d=JSON.parse(Buffer.concat(chunks).toString('utf8'))}catch{throw Error('메신저 응답을 읽을 수 없습니다.')}
 if(d.ok===false||d.error||d.result==='error')throw Error('메신저가 요청을 거부했습니다.')
 return d
}
export async function sendChannel(c,token,content,{fetcher=fetch,transactionId=randomUUID()}={}){
 if(validateChannel(c,token).length)fail(400,'채널 필수 설정이 없습니다.')
 if(bidirectional(c.kind)){const d=await botRequest(c.kind,token,c.kind==='telegram'?'sendMessage':'/channels/'+c.channelId+'/messages',{fetcher,body:c.kind==='telegram'?{chat_id:c.chatId,text:content}:{content,allowed_mentions:{parse:[]}}});const id=c.kind==='telegram'?d?.message_id:d?.id;if(!id)throw Error('전송 결과 메시지 ID 없음: 자동 재전송하지 않습니다.');return String(id)}
 let url,body,method='POST',basic
 const s=take(content,chunkLimit(c.kind)),enc=encodeURIComponent
 switch(c.kind){
  case 'slack':url='https://slack.com/api/chat.postMessage';body={channel:c.channelId,text:s};break
  case 'matrix':url=base(c.homeserver)+'/_matrix/client/v3/rooms/'+enc(c.channelId)+'/send/m.room.message/'+enc(transactionId);method='PUT';body={msgtype:'m.text',body:s};break
  case 'whatsapp':url='https://graph.facebook.com/'+enc(c.graphVersion)+'/'+enc(c.phoneNumberId)+'/messages';body={messaging_product:'whatsapp',to:c.chatId,type:'text',text:{body:s}};break
  case 'line':url='https://api.line.me/v2/bot/message/push';body={to:c.chatId,messages:[{type:'text',text:s}]};break
  case 'zulip':url=base(c.site)+'/api/v1/messages';basic=c.email;body={type:'stream',to:c.channelId,topic:c.topic||'DOMINION',content:s};break
  case 'mattermost':url=base(c.baseUrl)+'/api/v4/posts';body={channel_id:c.channelId,message:s};break
  case 'signal':url=base(c.bridgeUrl)+'/v2/send';body={number:c.phoneNumber,message:s,recipients:[c.chatId]};break
 }
 const d=await request(url,token,{method,body,basic,fetcher})
 const id=({slack:()=>d.ts,matrix:()=>d.event_id,whatsapp:()=>d.messages?.[0]?.id,line:()=>d.sentMessages?.[0]?.id||d.requestId,zulip:()=>d.id,mattermost:()=>d.id,signal:()=>d.timestamp})[c.kind]()
 if(id==null||!String(id).trim())throw Error('전송 결과 메시지 ID 없음: 자동 재전송하지 않습니다.')
 return String(id)
}
export async function diagnoseChannel(c,token,{fetcher=fetch}={}){
 const missing=validateChannel(c,token);if(missing.length)return {verified:false,configured:false,missing,message:'필수 설정을 확인하세요.'}
 if(bidirectional(c.kind)){try{const identity=await verifyBot(c,token,fetcher);return {verified:true,configured:true,status:'online',account:identity.username,message:'봇 및 지정 채널 확인'}}catch(e){return {verified:false,configured:true,message:e.message}}}
 let url,method='GET',basic
 switch(c.kind){
  case 'slack':url='https://slack.com/api/auth.test';method='POST';break
  case 'matrix':url=base(c.homeserver)+'/_matrix/client/v3/account/whoami';break
  case 'whatsapp':url='https://graph.facebook.com/'+encodeURIComponent(c.graphVersion)+'/'+encodeURIComponent(c.phoneNumberId)+'?fields=id,display_phone_number,verified_name';break
  case 'line':url='https://api.line.me/v2/bot/info';break
  case 'zulip':url=base(c.site)+'/api/v1/users/me';basic=c.email;break
  case 'mattermost':url=base(c.baseUrl)+'/api/v4/users/me';break
  case 'signal':url=base(c.bridgeUrl)+'/v1/about';break
 }
 try{const d=await request(url,token,{method,basic,fetcher});return {verified:true,configured:true,status:'online',account:d.user||d.user_id||d.display_phone_number||d.userId||d.email||d.username||c.phoneNumber,message:'인증 또는 브리지 연결 확인 (실제 전송·대상 접근은 별도 검증)'}}catch(e){return {verified:false,configured:true,message:e.message}}
}
