import {useEffect,useState} from 'react'
import {post,type Agent} from '../../api'
import {Button,TextInput,TextArea,SelectInput} from '../../components/Primitives'
import {FormField,Notice,Panel,useRemote} from '../../components/UI'

type Document={id:string;path:string;text:string;revision:number;updatedAt?:string;verification?:string}
type Skill={id:string;name:string;description:string;instructions:string;revision?:number;path?:string;source?:string}
type Revision={id:string;revision:number;text?:string;instructions?:string;updatedAt?:string}
type Refinement={id:string;status:string;error?:string;model?:string}

export function KnowledgeDocuments(){
 const agents=useRemote<Agent[]>('/api/agents',[])
 const [agentId,setAgentId]=useState(''),[kind,setKind]=useState<'document'|'skill'>('document')
 const [documents,setDocuments]=useState<Document[]>([]),[skills,setSkills]=useState<Skill[]>([])
 const [jobs,setJobs]=useState<Refinement[]>([])
 const [selected,setSelected]=useState<Document|Skill|null>(null),[path,setPath]=useState('projects/project.md')
 const [name,setName]=useState(''),[description,setDescription]=useState(''),[text,setText]=useState('')
 const [versions,setVersions]=useState<Revision[]>([]),[error,setError]=useState(''),[notice,setNotice]=useState(''),[busy,setBusy]=useState(false)
 const scope=agentId?{agentId}:{}
 const endpoint=kind==='document'?'/api/notebook':'/api/knowledge/skills'
 const clear=()=>{setSelected(null);setText('');setName('');setDescription('');setPath('projects/project.md');setVersions([]);setNotice('')}
 const load=async()=>{
  const [docs,catalog,status]=await Promise.all([
   post<{documents:Document[]}>('/api/notebook',{action:'list',...scope}),
   post<{items:Skill[]}>('/api/knowledge/skills',{action:'list',...scope}),
   post<{jobs:Refinement[]}>('/api/notebook',{action:'status',...scope}),
  ])
  setDocuments(docs.documents);setSkills(catalog.items);setJobs(status.jobs)
 }
 useEffect(()=>{clear();setError('');void load().catch(e=>setError((e as Error).message))},[agentId])
 const open=(item:Document|Skill)=>{
  setSelected(item);setVersions([]);setNotice('');setError('')
  if('text' in item){setPath(item.path);setText(item.text)}
  else{setName(item.name);setDescription(item.description);setText(item.instructions)}
 }
 const run=async(action:'save'|'history'|'restore'|'sync',version?:number)=>{
  if(busy)return
  setBusy(true);setError('');setNotice('')
  try{
   const identity=kind==='document'?{path}:{id:selected?.id,name}
   const expectedRevision=selected?.revision??0
   const body=action==='save'?(kind==='document'?{action:'write',text,expectedRevision}:{action:selected?'update':'create',instructions:text,description,expectedRevision})
    :{action,version,expectedRevision}
   const result=await post<{document?:Document;skill?:Skill;versions?:Revision[];mirrorError?:string}>(endpoint,{...scope,...identity,...body})
   if(action==='history')setVersions(result.versions??[])
   else{
    if(result.document)open(result.document)
    if(result.skill)open(result.skill)
    setNotice(result.mirrorError?`저장은 완료했지만 SKILL.md 동기화에 실패했습니다: ${result.mirrorError}`:action==='restore'?'이전 내용을 새 버전으로 복구했습니다.':'저장했습니다.')
    await load()
   }
  }catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 const download=()=>{
  const content=kind==='skill'?`---\nname: ${name}\ndescription: ${JSON.stringify(description)}\n---\n\n${text}\n`:text
  const url=URL.createObjectURL(new Blob([content],{type:'text/markdown;charset=utf-8'}))
  const a=document.createElement('a');a.href=url;a.download=kind==='document'?path.split('/').pop()||'PROJECT.md':`${name}-SKILL.md`;a.click();URL.revokeObjectURL(url)
 }
 return <div className="grid gap-4">
  <p className="text-sm text-muted">대화에서 쌓인 프로젝트의 현재 요구와 결정을 Markdown으로 관리합니다. 문서는 기존 기억 검색을 사용하며, 스킬은 반복 작업 절차를 담습니다. 비밀번호와 결제 정보는 보관소를 사용하세요.</p>
  <Notice message={error}/>{notice&&<p role="status" className="rounded-lg bg-surface-active p-3 text-sm text-ink">{notice}</p>}
  {jobs.length>0&&<details className="rounded-lg border border-divider p-3"><summary className="cursor-pointer text-sm">자동 정제 작업 상태</summary><div className="mt-2 grid gap-2">{jobs.map(job=><p key={job.id} className="break-words text-xs text-muted">{job.status} · {job.model}{job.error?` · ${job.error}`:''}</p>)}</div></details>}
  <div className="flex flex-wrap items-end gap-3">
   <FormField label="기억 범위"><SelectInput aria-label="문서 기억 범위" value={agentId} onChange={e=>setAgentId(e.target.value)}><option value="">개인 비서</option>{agents.value.map(a=><option key={a.id} value={a.id}>{a.name}</option>)}</SelectInput></FormField>
   <FormField label="종류"><SelectInput aria-label="지식 종류" value={kind} onChange={e=>{setKind(e.target.value as typeof kind);clear()}}><option value="document">프로젝트 MD</option><option value="skill">스킬 · SKILL.md</option></SelectInput></FormField>
   <Button disabled={busy} onClick={()=>void load().catch(e=>setError((e as Error).message))}>새로고침</Button>
   <Button disabled={busy} onClick={clear}>새로 작성</Button>
  </div>
  <div className="grid items-start gap-4 lg:grid-cols-3">
   <Panel className="grid min-w-0 gap-2 p-4">
    <h3 className="font-semibold">{kind==='document'?'프로젝트 문서':'활성 스킬'}</h3>
    {(kind==='document'?documents:skills).map(item=><Button key={item.id} className="justify-start overflow-hidden text-left" onClick={()=>open(item)}>{'text' in item?item.path:item.name} · v{item.revision??0}</Button>)}
    {(kind==='document'?documents:skills).length===0&&<p className="text-sm text-muted">아직 없습니다. 프로젝트를 대화로 설명하거나 여기에서 작성하세요.</p>}
   </Panel>
   <Panel className="grid min-w-0 gap-4 p-4 lg:col-span-2">
    {kind==='document'?<FormField label="문서 이름"><TextInput aria-label="문서 이름" value={path} disabled={!!selected||busy} onChange={e=>setPath(e.target.value)}/></FormField>:<>
     <FormField label="스킬 폴더 이름"><TextInput aria-label="스킬 폴더 이름" value={name} disabled={!!selected||busy} onChange={e=>setName(e.target.value)}/></FormField>
     <FormField label="사용 조건"><TextInput aria-label="스킬 사용 조건" value={description} onChange={e=>setDescription(e.target.value)}/></FormField>
    </>}
    <FormField label={kind==='document'?'정제된 Markdown':'스킬 절차와 검증 방법'}><TextArea aria-label="Markdown 내용" rows={16} value={text} onChange={e=>setText(e.target.value)}/></FormField>
    {selected&&<p className="break-all text-xs text-muted">버전 {selected.revision??0}{'verification' in selected?` · ${selected.verification}`:''}{kind==='skill'&&selected.path?` · ${selected.path}/SKILL.md`:''}</p>}
    <div className="flex flex-wrap gap-2">
     <Button variant="primary" disabled={busy||!text.trim()||(kind==='skill'&&selected!==null&&'source' in selected&&selected.source!=='authored')} onClick={()=>void run('save')}>저장</Button>
     <Button disabled={busy||!selected} onClick={()=>void run('history')}>버전 이력</Button>
     <Button disabled={!text.trim()} onClick={download}>MD 내보내기</Button>
     {kind==='document'&&selected&&<Button disabled={busy} onClick={()=>void run('sync')}>MD 파일 동기화</Button>}
     {kind==='skill'&&selected&&<Button disabled={busy} onClick={()=>void run('sync')}>SKILL.md 동기화</Button>}
    </div>
    {versions.map(v=><details key={v.id} className="rounded-lg border border-divider p-3"><summary className="cursor-pointer text-sm">버전 {v.revision} · {v.updatedAt}</summary><pre className="my-3 overflow-auto whitespace-pre-wrap break-words text-xs">{v.text??v.instructions}</pre><Button disabled={busy} onClick={()=>void run('restore',v.revision)}>이 버전으로 복구</Button></details>)}
   </Panel>
  </div>
 </div>
}
