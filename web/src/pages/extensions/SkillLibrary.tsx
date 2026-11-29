import {useState} from 'react'
import {del,post} from '../../api'
import {Button,TextInput,TextArea} from '../../components/Primitives'
import {Notice,useRemote,FormField} from '../../components/UI'
import {useLocale} from '../../i18n'

type Skill={id:string;name:string;instructions:string;enabled:boolean;source?:string;status?:string}
type CatalogSkill={id:string;name:string;description:string;source:string}
type SkillMode='all'|'installed'|'catalog'

/** Installed skills and discoverable skills are different surfaces over one Rust API. */
export function SkillLibrary({mode='all'}:{mode?:SkillMode}={}){
 const en=useLocale()==='en'
 const showInstalled=mode!=='catalog',showCatalog=mode!=='installed'
 const owned=useRemote<Skill[]>('/api/skills',[])
 // The installed list must remain usable with the marketplace offline.
 const catalog=useRemote<{items:CatalogSkill[]}>(showCatalog?'/api/skill-catalog':null,{items:[]})
 const [query,setQuery]=useState('')
 const [repo,setRepo]=useState('')
 const [editing,setEditing]=useState<Partial<Skill>>()
 const [busy,setBusy]=useState(false),[error,setError]=useState('')
 const act=async(fn:()=>Promise<unknown>)=>{
  if(busy)return
  setBusy(true);setError('')
  try{await fn();await Promise.all([owned.reload(),catalog.reload()])}
  catch(e){setError((e as Error).message)}
  finally{setBusy(false)}
 }
 const needle=query.trim().toLowerCase()
 const installed=owned.value.filter(skill=>[skill.name,skill.instructions].join(' ').toLowerCase().includes(needle))
 const available=catalog.value.items.filter(item=>!owned.value.some(skill=>skill.id===item.id||skill.name===item.name)&&[item.name,item.description,item.source].join(' ').toLowerCase().includes(needle))
 const title=mode==='catalog'?(en?'Skill marketplace':'스킬 마켓'):mode==='installed'?(en?'Installed skills':'설치된 스킬'):(en?'Skills':'스킬')
 return <section className="min-w-0 p-4 sm:p-8" aria-label={title} data-skill-surface={mode}>
  <div className="mb-5 flex flex-wrap items-center justify-between gap-3">
   <div><h2 className="m-0 text-lg font-bold text-ink">{title}</h2><p className="mt-1 text-xs text-muted">{mode==='catalog'?(en?'Discover and import reusable workflows.':'재사용 가능한 작업 지침을 찾아 가져옵니다.'):(en?'Manage active instructions and permissions.':'설치된 스킬의 지침과 활성 상태를 관리합니다.')}</p></div>
   {showInstalled&&<Button onClick={()=>setEditing({name:'',instructions:'',enabled:false})}>{en?'Create skill':'스킬 만들기'}</Button>}
  </div>
  <TextInput aria-label={en?'Search skills':'스킬 검색'} value={query} onChange={e=>setQuery(e.target.value)} placeholder={en?'Search by name or description':'이름이나 설명으로 검색'} className="mb-4 w-full"/>
  <Notice message={error||owned.error||(showCatalog?catalog.error:'')}/>
  {showInstalled&&editing&&<div className="mb-6 grid gap-4 rounded-2xl border border-divider bg-surface p-5" aria-label={en?'Edit skill':'스킬 편집'}>
   <FormField label={en?'Name':'이름'}><TextInput value={editing.name||''} onChange={e=>setEditing({...editing,name:e.target.value})}/></FormField>
   <FormField label={en?'Instructions':'작업 지침'}><TextArea rows={10} value={editing.instructions||''} onChange={e=>setEditing({...editing,instructions:e.target.value})}/></FormField>
   <div className="flex gap-2"><Button disabled={busy||!editing.name?.trim()||!editing.instructions?.trim()} onClick={()=>void act(async()=>{await post('/api/skills',editing);setEditing(undefined)})}>{en?'Save':'저장'}</Button><Button variant="ghost" onClick={()=>setEditing(undefined)}>{en?'Close':'닫기'}</Button></div>
  </div>}
  {showCatalog&&<div className="mb-6 flex flex-wrap gap-2">
   <TextInput aria-label={en?'Skill repository':'스킬 저장소'} value={repo} onChange={e=>setRepo(e.target.value)} placeholder="https://github.com/owner/repository" className="min-w-[180px] flex-1"/>
   <Button variant="secondary" disabled={busy||!repo.trim()} onClick={()=>void act(()=>post('/api/skills/import-repo',{repo:repo.trim()}))}>{en?'Import repository':'저장소 가져오기'}</Button>
  </div>}
  {(showInstalled&&owned.loading||showCatalog&&catalog.loading)&&<p role="status" className="mb-4 text-sm text-muted">{en?'Loading skills…':'스킬을 불러오는 중…'}</p>}
  {showInstalled&&<div className="mb-8">
   {mode==='all'&&<h3 className="mb-3 text-sm font-semibold text-ink">{en?'Installed':'설치됨'}</h3>}
   <div className="grid grid-cols-[repeat(auto-fill,minmax(min(100%,260px),1fr))] gap-4">{installed.map(skill=><article key={skill.id} className="rounded-2xl border border-divider bg-surface p-5">
    <div className="flex items-start justify-between gap-2"><h3 className="font-bold text-ink">{skill.name}</h3><span className={'rounded-md px-2 py-1 text-[10px] font-semibold '+(skill.enabled?'bg-emerald-50 text-emerald-700':'bg-surface-hover text-muted')}>{skill.enabled?(en?'Enabled':'활성'):(en?'Disabled':'비활성')}</span></div>
    <p className="my-3 line-clamp-3 text-sm text-muted">{skill.instructions}</p>
    <div className="flex flex-wrap gap-2">
     <Button disabled={busy} onClick={()=>void act(()=>post('/api/skills',{...skill,enabled:!skill.enabled,status:!skill.enabled?'approved':'draft'}))}>{skill.enabled?(en?'Disable':'비활성화'):(en?'Enable':'활성화')}</Button>
     <Button variant="ghost" onClick={()=>setEditing(skill)}>{en?'Settings':'설정'}</Button>
     <Button variant="ghost" disabled={busy} onClick={()=>{if(window.confirm(en?'Remove this installed skill?':'이 스킬을 제거하시겠습니까?'))void act(()=>del('/api/skills/'+encodeURIComponent(skill.id)))}}>{en?'Remove':'제거'}</Button>
    </div>
   </article>)}</div>
   {!owned.loading&&!installed.length&&<p role="status" className="rounded-xl border border-dashed border-divider p-8 text-center text-sm text-muted">{en?'No installed skills match your search.':'일치하는 설치된 스킬이 없습니다.'}</p>}
  </div>}
  {showCatalog&&<div>
   {mode==='all'&&<h3 className="mb-3 text-sm font-semibold text-ink">{en?'Discover':'둘러보기'}</h3>}
   <div className="grid grid-cols-[repeat(auto-fill,minmax(min(100%,260px),1fr))] gap-4">{available.map(item=><article key={item.id} className="rounded-2xl border border-divider bg-surface p-5">
    <h3 className="font-bold text-ink">{item.name}</h3>
    <p className="my-3 line-clamp-3 text-sm text-muted">{item.description}</p>
    <Button disabled={busy} onClick={()=>void act(()=>post('/api/skill-catalog/import',{id:item.id}))}>{en?'Add':'추가'}</Button>
   </article>)}</div>
   {!catalog.loading&&!available.length&&<p role="status" className="rounded-xl border border-dashed border-divider p-8 text-center text-sm text-muted">{en?'No new skills match your search.':'추가할 수 있는 스킬이 없습니다.'}</p>}
  </div>}
 </section>
}
