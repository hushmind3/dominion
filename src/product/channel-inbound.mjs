// Rust telegram.rs / discord.rs / bridge.rs (2a3ce003): REST poll only.
const snow=x=>typeof x==='string'&&/^\d{1,20}$/.test(x)
const numeric=x=>Number.isSafeInteger(x)?String(x):''
export const bidirectional=kind=>kind==='discord'||kind==='telegram'
export const userIds=x=>[...new Set((Array.isArray(x)?x:typeof x==='string'?x.split(/[\s,]+/):[]).map(String).map(x=>x.trim()).filter(Boolean))]
export async function botRequest(kind,token,path,{body,fetcher=fetch}={}){
 if(kind==='telegram'&&!/^\d+:[A-Za-z0-9_-]+$/.test(token))throw Error('Telegram Bot Token 형식 오류')
 if(kind==='discord'&&(!token||/[\r\n]/.test(token)))throw Error('Discord Bot Token 형식 오류')
 const url=kind==='telegram'?'https://api.telegram.org/bot'+token+'/'+path:'https://discord.com/api/v10'+path
 const headers={accept:'application/json',...(kind==='discord'?{authorization:'Bot '+token}:{}),...(body?{'content-type':'application/json'}:{})}
 let response
 try{response=await fetcher(url,{method:body?'POST':'GET',headers,...(body?{body:JSON.stringify(body)}:{}),redirect:'error',signal:AbortSignal.timeout(20000)})}catch{throw Error('봇 연결 실패')}
 if(!response.ok){await response.body?.cancel().catch(()=>{});throw Error('봇 HTTP '+response.status)}
 const chunks=[];let size=0
 if(response.body)for await(const chunk of response.body){size+=chunk.length;if(size>2*1024*1024)throw Error('봇 응답 크기 제한');chunks.push(chunk)}
 let d;try{d=JSON.parse(Buffer.concat(chunks).toString('utf8'))}catch{throw Error('봇 응답 형식 오류')}
 if(kind==='telegram'){if(d.ok!==true)throw Error('Telegram 요청 실패');return d.result}
 return d
}
export async function verifyBot(c,token,fetcher){
 const call=(path,body)=>botRequest(c.kind,token,path,{body,fetcher})
 if(c.kind==='telegram'){
  const user=await call('getMe',{}),chat=await call('getChat',{chat_id:c.chatId})
  if(user?.is_bot!==true||!numeric(user.id)||numeric(chat?.id)!==c.chatId)throw Error('Telegram 봇 또는 채팅 식별자 확인 실패')
  return {id:String(user.id),username:user.username||''}
 }
 const user=await call('/users/@me'),channel=await call('/channels/'+c.channelId)
 if(user?.bot!==true||!snow(user.id)||channel?.id!==c.channelId||channel.guild_id!==c.guildId)throw Error('Discord 봇 또는 서버·채널 식별자 확인 실패')
 return {id:user.id,username:user.username||''}
}
export function acceptedMessage(c,m,identity){
 const tg=c.kind==='telegram',a=tg?m?.from:m?.author
 const id=tg?numeric(m?.message_id):m?.id,authorId=tg?numeric(a?.id):a?.id
 const content=tg?m?.text:m?.content
 if(!id||!authorId||authorId===identity.id||a?.is_bot||a?.bot||m?.sender_chat||m?.webhook_id||typeof content!=='string'||!content.trim()||content.length>32000)return null
 if(tg?numeric(m?.chat?.id)!==c.chatId:!snow(id)||!snow(authorId)||m.channel_id!==c.channelId||m.guild_id&&m.guild_id!==c.guildId||m.type!==undefined&&![0,19].includes(m.type))return null
 const allowed=userIds(c.allowedUserIds)
 // Require explicit human allowlist for inbound control of a local Pi account.
 if(!allowed.includes(authorId))return null
 if(c.mentionOnly!==false){
  const mentioned=tg?m.chat?.type==='private'||identity.username&&content.toLowerCase().includes('@'+identity.username.toLowerCase())||numeric(m.reply_to_message?.from?.id)===identity.id:m.mentions?.some(u=>u.id===identity.id)
  if(!mentioned)return null
 }
 return {messageId:id,authorId,authorName:String(a.global_name||a.username||a.first_name||authorId).slice(0,120),content}
}
export async function pollBot(c,token,runtime,{fetcher=fetch,onMessage,onCursor}){
 const call=(path,body)=>botRequest(c.kind,token,path,{body,fetcher})
 const identity=runtime?.identity||await verifyBot(c,token,fetcher)
 const save=cursor=>onCursor({identity,cursor})
 if(c.kind==='telegram'){
  const offset=runtime?.cursor??-1
  const updates=await call('getUpdates',{offset,limit:offset<0?1:100,timeout:offset<0?0:3,allowed_updates:['message']})
  if(!Array.isArray(updates))throw Error('Telegram 업데이트 형식 오류')
  let next=offset<0?0:offset
  for(const u of updates.sort((a,b)=>a.update_id-b.update_id)){
   if(!Number.isSafeInteger(u.update_id))throw Error('Telegram update_id 오류')
   if(offset>=0&&u.update_id<offset)continue
   if(offset>=0){const m=acceptedMessage(c,u.message,identity);if(m)await onMessage(m)}
   next=Math.max(next,u.update_id+1);await save(next)
  }
  await save(next);return
 }
 const prefix='/channels/'+c.channelId+'/messages?limit='
 if(!runtime?.cursor){
  const latest=await call(prefix+'1')
  if(!Array.isArray(latest)||latest[0]&&!snow(latest[0].id))throw Error('Discord 수신 위치 오류')
  await save(latest[0]?.id||((BigInt(Date.now())-1420070400000n)<<22n).toString());return
 }
 if(!snow(runtime.cursor))throw Error('Discord 수신 위치 오류')
 const boundary=BigInt(runtime.cursor),messages=new Map();let query=prefix+'100&after='+runtime.cursor,previous
 for(let pages=0;;pages++){
  if(pages>=21)throw Error('Discord 대기 메시지 2000개 초과: 수신 위치 보존')
  const page=await call(query)
  if(!Array.isArray(page)||page.some(m=>!snow(m.id)))throw Error('Discord 메시지 형식 오류')
  let oldest,reached=page.length<100
  for(const m of page){const id=BigInt(m.id);if(oldest===undefined||id<oldest)oldest=id;if(id<=boundary)reached=true;else messages.set(m.id,m)}
  if(messages.size>2000)throw Error('Discord 대기 메시지 2000개 초과: 수신 위치 보존')
  if(reached||oldest===undefined)break
  if(previous!==undefined&&oldest>=previous)throw Error('Discord 페이지 순서 오류')
  previous=oldest;query=prefix+'100&before='+oldest
 }
 for(const m of [...messages.values()].sort((a,b)=>BigInt(a.id)<BigInt(b.id)?-1:1)){
  const accepted=acceptedMessage(c,m,identity);if(accepted)await onMessage(accepted)
  await save(m.id)
 }
}
