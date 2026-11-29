import {useState} from 'react'
import {Bot,FileText} from 'lucide-react'
import {Button,PageContainer} from '../components/Primitives'
import {SystemPromptPanel} from './memory/SystemPromptPanel'
import {AgentsPage} from './Agents'
import {useLocale} from '../i18n'
import {GroupPromptPanel} from './GroupPromptPanel'

export function PromptsPage(){
 const english=useLocale()==='en',tr=(ko:string,en:string)=>english?en:ko
 const [tab,setTab]=useState<'shared'|'personas'|'groups'>('shared')
 return <PageContainer>
  <header className="mb-5"><h1 className="text-2xl font-semibold text-ink">{tr('프롬프트와 페르소나','Prompts and personas')}</h1><p className="mt-1 text-sm text-muted">{tr('공통 시스템 지침과 각 작업 도우미의 설정을 관리하세요.','Manage shared system instructions and assistant settings.')}</p></header>
  <nav aria-label={tr('프롬프트 종류','Prompt type')} className="mb-5 flex flex-wrap gap-2">
   <Button variant={tab==='shared'?'primary':'secondary'} onClick={()=>setTab('shared')}><FileText size={15}/>{tr('공통·시스템 지침','Shared instructions')}</Button>
   <Button variant={tab==='personas'?'primary':'secondary'} onClick={()=>setTab('personas')}><Bot size={15}/>{tr('도우미·페르소나','Assistants & personas')}</Button>
   <Button variant={tab==='groups'?'primary':'secondary'} onClick={()=>setTab('groups')}><Bot size={15}/>{tr('그룹 지침','Group instructions')}</Button>
  </nav>
  {tab==='shared'?<SystemPromptPanel/>:tab==='personas'?<AgentsPage/>:<GroupPromptPanel/>}
 </PageContainer>
}
