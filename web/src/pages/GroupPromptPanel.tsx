import {useEffect,useState} from 'react'
import {get,post,type Agent} from '../api'
import {Button,SelectInput,TextArea} from '../components/Primitives'
import {FormField,Notice,useRemote} from '../components/UI'
import {useLocale} from '../i18n'

type Room={id:string;name:string;agentIds:string[]}
type Preview={common:string;prompt:string;commonOverride?:string|null;finalOverride?:string|null}

export function GroupPromptPanel(){
 const en=useLocale()==='en',tr=(ko:string,english:string)=>en?english:ko
 const rooms=useRemote<Room[]>('/api/rooms',[]),agents=useRemote<Agent[]>('/api/agents',[])
 const [roomId,setRoomId]=useState(''),[agentId,setAgentId]=useState('')
 const room=rooms.value.find(item=>item.id===roomId)||rooms.value[0]
 const roster=agents.value.filter(agent=>room?.agentIds.includes(agent.id))
 const agent=roster.find(item=>item.id===agentId)||roster[0]
 const [preview,setPreview]=useState<Preview|null>(null),[common,setCommon]=useState(''),[final,setFinal]=useState('')
 const [dirty,setDirty]=useState(false),[busy,setBusy]=useState(false),[error,setError]=useState(''),[notice,setNotice]=useState('')
 useEffect(()=>{if(!room)return;let alive=true;setDirty(false);setError('');setNotice('');
  get<Preview>(`/api/rooms/${encodeURIComponent(room.id)}/system-prompt?agentId=${encodeURIComponent(agent?.id||'')}`)
   .then(value=>{if(alive){setPreview(value);setCommon(value.commonOverride??value.common);setFinal(value.finalOverride??value.prompt)}})
   .catch(reason=>{if(alive)setError((reason as Error).message)})
  return()=>{alive=false}
 },[room?.id,agent?.id])
 const save=async()=>{if(!room||!preview||busy||!dirty)return;setBusy(true);setError('');setNotice('')
  try{await post(`/api/rooms/${encodeURIComponent(room.id)}/system-prompt`,{
   ...(common!==(preview.commonOverride??preview.common)?{common,expectedCommon:preview.commonOverride??null}:{}),
   ...(final!==(preview.finalOverride??preview.prompt)?{final,expectedFinal:preview.finalOverride??null}:{})
  });setDirty(false);setNotice(tr('그룹 지침을 저장했습니다. 다음 답변부터 적용됩니다.','Group instructions saved for subsequent turns.'))
   const value=await get<Preview>(`/api/rooms/${encodeURIComponent(room.id)}/system-prompt?agentId=${encodeURIComponent(agent?.id||'')}`);setPreview(value);setCommon(value.commonOverride??value.common);setFinal(value.finalOverride??value.prompt)
  }catch(reason){setError((reason as Error).message)}finally{setBusy(false)}
 }
 if(rooms.loading)return <p className="text-sm text-muted">{tr('그룹 불러오는 중…','Loading groups…')}</p>
 if(!rooms.value.length)return <Notice message={tr('편집할 그룹이 없습니다. 그룹 화면에서 먼저 만들어 주세요.','There are no groups to edit. Create one on the Groups page first.',en)}/>
 return <div className="grid gap-4">
  <FormField label={tr('수정할 그룹','Group')}><SelectInput value={room?.id||''} disabled={busy} onChange={event=>setRoomId(event.target.value)}>{rooms.value.map(item=><option key={item.id} value={item.id}>{item.name}</option>)}</SelectInput></FormField>
  {roster.length>1&&<FormField label={tr('미리볼 AI','Preview for AI')}><SelectInput value={agent?.id||''} disabled={busy} onChange={event=>setAgentId(event.target.value)}>{roster.map(item=><option key={item.id} value={item.id}>{item.name}</option>)}</SelectInput></FormField>}
  <FormField label={tr('그룹 공통 지침','Shared group instructions')}><TextArea rows={8} disabled={busy||!preview} value={common} onChange={event=>{setCommon(event.target.value);setDirty(true)}}/></FormField>
  <FormField label={tr('그룹 시스템 프롬프트','Group system prompt')}><TextArea rows={12} disabled={busy||!preview} value={final} onChange={event=>{setFinal(event.target.value);setDirty(true)}}/></FormField>
  <Notice message={error}/>{notice&&<p role="status" className="text-sm text-success">{notice}</p>}
  <div className="flex justify-end"><Button variant="primary" disabled={!dirty||busy||common.length>32000||final.length>32000} onClick={()=>void save()}>{tr('그룹 지침 저장','Save group instructions')}</Button></div>
 </div>
}
