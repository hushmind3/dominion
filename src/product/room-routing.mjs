// Product routing port from branch2 2a3ce003, rooms.rs.
// Native Pi owns every individual agent turn.
const fail=message=>{throw Object.assign(Error(message),{status:400})}
const deep=input=>Array.from(input).length>240||['분석','설계','구현','검토','조사','테스트','버그','최적화','리팩터','원인','해결','비교','계획','문서','아키텍처','리뷰','debug','refactor','design','analyze','investigate'].some(x=>input.toLowerCase().includes(x))
const boundary=c=>!c||!/[\p{L}\p{N}_.-]/u.test(c)
const ids=value=>{if(!Array.isArray(value)||value.some(v=>typeof v!=='string'||!v.trim()))fail('참가 에이전트 ID 배열이 필요합니다.');const list=[...new Set(value)];if(list.length>32)fail('참가자는 최대 32명입니다.');return list}
export function mentionText(input){
 let fence=null,out=''
 for(const line of input.split(/\r?\n/)){
  const trimmed=line.trimStart(),m=trimmed.match(/^([\x60~])\1{2,}/)
  if(m){if(!fence){fence=[m[1],m[0].length];out+='\n';continue}if(fence[0]===m[1]&&m[0].length>=fence[1]&&!trimmed.slice(m[0].length).trim()){fence=null;out+='\n';continue}}
  if(fence||trimmed.startsWith('>')){out+='\n';continue}
  let inline=false,url=false
  for(let i=0;i<line.length;i++){const ch=line[i];if(!inline&&/^https?:\/\//i.test(line.slice(i)))url=true;if(url&&!/[\s)\]>"]/u.test(ch)){out+=' ';continue}url=false;if(ch==='\x60'){inline=!inline;out+=' '}else out+=inline?' ':ch}
  out+='\n'
 }
 return out
}
function mentions(roster,agents,input){
 const text=mentionText(input).toLowerCase(),end=text.trim().replace(/[.!?。！？]+$/u,'').trimEnd()
 const directive=['해','해줘','해봐','해라','해줘요','해주세요','해 주세요','말해','말해줘','답해','답해줘','읽어','읽어줘','찾아','찾아줘','해주시겠어요','확인해주세요','확인해줘','정리해줘','검토해줘','진행해줘','작성해줘','조사해줘'].some(x=>end.endsWith(x))
 const hits=[]
 for(let order=0;order<roster.length;order++){
  const id=roster[order],agent=agents.get(id)
  const aliases=[...new Set([id,agent.name,...(agent.aliases||[])].filter(x=>typeof x==='string'&&x.trim()&&Array.from(x).length<=80).map(x=>x.toLowerCase()))]
  for(const alias of aliases)for(const marked of [true,false]){
   if(!marked&&Array.from(alias).length<2)continue
   const marker=(marked?'@':'')+alias
   for(let pos=text.indexOf(marker);pos>=0;pos=text.indexOf(marker,pos+marker.length)){
    if(!boundary(text[pos-1])||!marked&&text[pos-1]==='@')continue
    const after=text.slice(pos+marker.length)
    const particles=['야','아','님께','님','씨','에게','한테','께',...(directive?['와','과','랑','이랑','가','이','은','는']:[])]
    if(marked?boundary(after[0]):particles.some(p=>after.startsWith(p)&&boundary(after[p.length])))hits.push({pos,len:marker.length,order,id,alias})
   }
  }
 }
 hits.sort((a,b)=>a.pos-b.pos||b.len-a.len||a.order-b.order)
 for(let i=1;i<hits.length;i++)if(hits[i].pos===hits[i-1].pos&&hits[i].alias===hits[i-1].alias&&hits[i].id!==hits[i-1].id)fail('같은 이름의 참가자가 있습니다. @에이전트ID로 지정하세요.')
 return [...new Set(hits.map(h=>h.id))]
}
export function planSpeakers(room,input,agentList,explicit){
 const roster=ids(room.agentIds),agents=new Map(agentList.map(a=>[a.id,a]))
 if(!roster.length)fail('대화방 참가자가 없습니다.')
 for(const id of roster)if(!agents.has(id)||agents.get(id).enabled===false)fail('참가 에이전트를 찾을 수 없거나 비활성 상태입니다: '+id)
 if(explicit!==undefined){const selected=ids(explicit);if(selected.some(id=>!roster.includes(id)))fail('응답자는 대화방 참가자 중에서 선택하세요.');return selected}
 const selected=mentions(roster,agents,input)
 if(selected.length)return selected
 const mode=room.routingMode||'discussion'
 if(mode==='mentioned')return []
 if(mode==='round_robin')return [roster[(room.nextSpeakerIndex||0)%roster.length]]
 if(mode!=='discussion')fail('지원하지 않는 발언 방식')
 if(roster.length<=3||room.maxTurns>=roster.length||['다들','다 같이','다같이','모두','모든','전원','전부','각자','나머지','나머지도','아홉','9명','인사','everyone','all agents'].some(x=>input.toLowerCase().includes(x)))return roster
 const count=Math.min(roster.length,deep(input)?6:Array.from(input).length<=60?2:3)
 const terms=[...new Set((input+' '+(room.topic||'')).toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(t=>Array.from(t).length>=2))]
 const scores=roster.map((id,index)=>{const a=agents.get(id),desc=[a.name,a.description,a.role,a.systemPrompt,...(a.aliases||[])].join(' ').toLowerCase();return {index,score:terms.filter(t=>desc.includes(t)).length+(index===0?1:0)}}).sort((a,b)=>b.score-a.score||a.index-b.index).slice(0,count).map(x=>x.index)
 if(!scores.includes(0))scores[scores.length-1]=0
 return scores.sort((a,b)=>a-b).map(i=>roster[i])
}
export function modelPool(room,agents){
 const values=room.models?.length?room.models:room.autoModels===false?[]:room.agentIds.map(id=>agents.find(a=>a.id===id)).filter(Boolean)
 const seen=new Set()
 return values.filter(a=>{if(!a.providerId||!a.model)return false;const key=a.providerId+'|'+a.model;if(seen.has(key))return false;seen.add(key);return true}).map(a=>({providerId:a.providerId,model:a.model,reasoningEffort:a.reasoningEffort}))
}
