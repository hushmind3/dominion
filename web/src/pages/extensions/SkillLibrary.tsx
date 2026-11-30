import {useMemo,useState} from 'react'
import {BookOpenText,CheckCircle2,Download,Plus,RefreshCw,Search,ShieldCheck,Upload,X} from 'lucide-react'
import {post,del} from '../../api'
import {Button,TextInput,TextArea} from '../../components/Primitives'
import {Notice,useRemote,FormField} from '../../components/UI'
import {useLocale} from '../../i18n'
import {isSkillActive,toggledSkill} from '../../features/skills/status'

type Skill={
 id:string;name:string;instructions:string;description?:string;
 enabled:boolean;source?:string;status?:string
}
type CatalogSkill={
 id:string;name:string;description:string;source:string;
 ecosystem?:string;importMode?:string;kind?:string;installed?:boolean
}
type Filter='all'|'active'|'inactive'

const sourceLabel=(item:CatalogSkill):string=>{
 if(item.kind==='claude-command')return 'Claude Code · Command'
 switch(item.ecosystem){
  case 'claude-code':return 'Claude Code'
  case 'github-copilot':return 'GitHub Copilot'
  case 'agent-skills':return 'Agent Skills'
  case 'codex':return 'Codex'
  case 'cursor':return 'Cursor'
  case 'gemini-cli':return 'Gemini CLI'
  case 'opencode':return 'OpenCode'
  default:return item.source
 }
}

export function SkillLibrary(){
 const en=useLocale()==='en'
 const owned=useRemote<Skill[]>('/api/skills',[])
 const catalog=useRemote<{items:CatalogSkill[],truncated?:boolean}>('/api/skill-catalog',{items:[]})
 const [query,setQuery]=useState('')
 const [filter,setFilter]=useState<Filter>('all')
 const [repo,setRepo]=useState('')
 const [editing,setEditing]=useState<Partial<Skill>>()
 const [busy,setBusy]=useState(false)
 const [error,setError]=useState('')
 const [notice,setNotice]=useState('')
 const needle=query.trim().toLocaleLowerCase()
 const installed=useMemo(()=>owned.value.filter(item=>
  (filter==='all'||isSkillActive(item)===(filter==='active')) &&
  [item.name,item.description||'',item.source||'',item.instructions.slice(0,3000)]
   .join(' ').toLocaleLowerCase().includes(needle)),[owned.value,filter,needle])
 const discovered=useMemo(()=>catalog.value.items.filter(item=>
  !item.installed&&[item.name,item.description,item.source,item.ecosystem||'']
   .join(' ').toLocaleLowerCase().includes(needle)),[catalog.value.items,needle])
 const activeCount=owned.value.filter(isSkillActive).length

 const act=async(fn:()=>Promise<unknown>,success:string)=>{
  if(busy)return
  setBusy(true);setError('');setNotice('')
  try{
   await fn()
   await Promise.all([owned.reload(),catalog.reload()])
   setNotice(success)
  }catch(e){setError((e as Error).message)}
  finally{setBusy(false)}
 }
 const save=()=>void act(async()=>{
  if(!editing?.name?.trim()||!editing.instructions?.trim())throw Error(en?'Name and instructions are required.':'이름과 지시문을 입력하세요.')
  await post('/api/skills',{...editing,name:editing.name.trim(),instructions:editing.instructions})
  setEditing(undefined)
 },en?'Skill saved.':'스킬을 저장했습니다.')
 const refresh=()=>void act(async()=>{await Promise.all([owned.reload(),catalog.reload()])},en?'Library refreshed.':'목록을 새로고침했습니다.')

 return <section className="mx-auto max-w-[1380px] px-4 py-5 sm:px-7 sm:py-7" aria-label={en?'Skills':'스킬'}>
  <header className="mb-6 flex flex-wrap items-start justify-between gap-4">
   <div className="min-w-0">
    <div className="mb-2 flex items-center gap-2 text-brand"><BookOpenText size={19}/><span className="text-xs font-bold tracking-wide">DOMINION SKILLS</span></div>
    <h2 className="text-xl font-bold text-ink sm:text-2xl">{en?'Skill library':'스킬 라이브러리'}</h2>
    <p className="mt-1 max-w-[780px] text-sm leading-6 text-muted">
     {en?'Add reusable procedures from your workspace or external tools. Imported skills start disabled until you review and activate them.':
      '작업 지침을 추가하고 필요한 순간 에이전트에 연결합니다. 외부 스킬은 검토 후 활성화할 수 있습니다.'}
    </p>
   </div>
   <Button variant="secondary" disabled={busy} onClick={()=>setEditing({name:'',instructions:'',enabled:false,status:'draft'})}>
    <Plus size={16}/>{en?'Create skill':'스킬 만들기'}
   </Button>
  </header>

  <div className="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-divider bg-canvas px-4 py-3">
   <div className="flex flex-wrap items-center gap-3 text-xs text-muted" aria-label={en?'Skill counts':'스킬 개수'}>
    <span><strong className="text-ink">{owned.value.length}</strong> {en?'installed':'설치됨'}</span>
    <span className="h-4 w-px bg-divider"/>
    <span className="inline-flex items-center gap-1"><CheckCircle2 size={13}/><strong className="text-ink">{activeCount}</strong> {en?'active':'활성'}</span>
    <span className="h-4 w-px bg-divider"/>
    <span><strong className="text-ink">{catalog.value.items.length}</strong> {en?'discovered':'발견됨'}</span>
   </div>
   <Button size="sm" variant="ghost" disabled={busy} onClick={refresh}><RefreshCw size={14}/>{en?'Refresh':'새로고침'}</Button>
  </div>

  <div className="mb-5 flex flex-wrap items-center gap-3">
   <div className="relative min-w-[220px] flex-1">
    <Search size={16} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted"/>
    <TextInput className="!pl-9" aria-label={en?'Search skills':'스킬 검색'} value={query} onChange={e=>setQuery(e.target.value)}
     placeholder={en?'Search by name, description, or source':'이름·설명·출처 검색'}/>
   </div>
   <div className="flex rounded-xl border border-divider bg-canvas p-1" aria-label={en?'Filter installed skills':'설치된 스킬 필터'}>
    {(['all','active','inactive'] as const).map(value=><Button key={value} size="sm"
     variant={filter===value?'secondary':'ghost'} aria-pressed={filter===value}
     onClick={()=>setFilter(value)}>{value==='all'?(en?'All':'전체'):value==='active'?(en?'Active':'활성'):(en?'Inactive':'비활성')}</Button>)}
   </div>
  </div>
  <Notice message={error||owned.error||catalog.error}/>
  {notice&&<p role="status" className="mb-4 rounded-lg border border-divider px-3 py-2 text-xs text-ink">{notice}</p>}

  {editing&&<section className="mb-7 rounded-2xl border border-divider bg-canvas p-4 shadow-sm sm:p-6" aria-label={en?'Skill editor':'스킬 편집'}>
   <div className="mb-4 flex items-center justify-between gap-3">
    <h3 className="font-bold text-ink">{editing.id?(en?'Edit skill':'스킬 수정'):(en?'New skill':'새 스킬')}</h3>
    <Button size="sm" variant="ghost" onClick={()=>setEditing(undefined)} aria-label={en?'Close editor':'편집 닫기'}><X size={17}/></Button>
   </div>
   <div className="grid gap-4">
    <FormField label={en?'Name':'이름'}><TextInput value={editing.name||''} onChange={e=>setEditing({...editing,name:e.target.value})}/></FormField>
    <FormField label={en?'Instructions':'작업 지침'}><TextArea rows={12} value={editing.instructions||''}
     onChange={e=>setEditing({...editing,instructions:e.target.value})}/></FormField>
    <p className="text-xs text-muted">{en?'Instructions are used only when the skill is enabled and relevant to the task.':
     '활성화되고 작업과 관련된 지침만 에이전트의 판단에 사용됩니다.'}</p>
    <div className="flex gap-2">
     <Button disabled={busy||!editing.name?.trim()||!editing.instructions?.trim()} onClick={save}>{en?'Save':'저장'}</Button>
     <Button variant="ghost" onClick={()=>setEditing(undefined)}>{en?'Cancel':'취소'}</Button>
    </div>
   </div>
  </section>}

  <section className="mb-7" aria-label={en?'Installed skills':'설치된 스킬'}>
   <div className="mb-3 flex items-center justify-between gap-2">
    <h3 className="text-base font-bold text-ink">{en?'Your skills':'내 스킬'}</h3>
    <span className="text-xs text-muted">{installed.length} {en?'shown':'개 표시'}</span>
   </div>
   <div className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">
    {installed.map(skill=><article key={skill.id} className="flex min-w-0 flex-col rounded-2xl border border-divider bg-surface p-4 shadow-sm">
     <div className="flex items-start justify-between gap-2">
      <div className="min-w-0">
       <h4 className="truncate font-semibold text-ink" title={skill.name}>{skill.name}</h4>
       <p className="mt-1 truncate text-xs text-muted">{skill.source||'DOMINION'}</p>
      </div>
      <span className={'shrink-0 rounded-full px-2 py-1 text-[11px] font-semibold '+(isSkillActive(skill)?'bg-brand-soft text-brand':'bg-canvas text-muted')}>
       {isSkillActive(skill)?(en?'Active':'활성'):(en?'Review / off':'검토 / 중지')}
      </span>
     </div>
     <p className="my-4 min-h-14 line-clamp-3 break-words text-sm leading-5 text-muted">
      {skill.description||skill.instructions.slice(0,320)}
     </p>
     <div className="mt-auto grid grid-cols-2 gap-2 border-t border-divider pt-3">
      <Button size="sm" className="!w-full" disabled={busy} variant={isSkillActive(skill)?'secondary':'primary'}
       onClick={()=>void act(()=>post('/api/skills',toggledSkill(skill)),
        isSkillActive(skill)?(en?'Skill disabled.':'스킬을 비활성화했습니다.'):(en?'Skill enabled.':'스킬을 활성화했습니다.'))}>
       {isSkillActive(skill)?(en?'Disable':'비활성화'):(en?'Enable':'활성화')}
      </Button>
      <Button size="sm" variant="ghost" className="!w-full" disabled={busy} onClick={()=>setEditing(skill)}>{en?'Edit':'수정'}</Button>
      <a href={'/api/skills/'+encodeURIComponent(skill.id)+'/export'} download={skill.name+'.md'}
       className="inline-flex min-h-9 items-center justify-center gap-1 rounded-lg border border-divider px-2 text-xs text-muted hover:bg-canvas hover:text-ink">
       <Download size={14}/>{en?'Export':'내보내기'}
      </a>
      <Button size="sm" variant="ghost" className="!w-full" disabled={busy} onClick={()=>{
       if(window.confirm(en?'Remove this skill?':'스킬을 제거하시겠습니까?')){
        void act(()=>del('/api/skills/'+encodeURIComponent(skill.id)),en?'Skill removed.':'스킬을 제거했습니다.')
       }
      }}>{en?'Remove':'제거'}</Button>
     </div>
    </article>)}
   </div>
   {!installed.length&&<div className="rounded-2xl border border-dashed border-divider bg-canvas px-5 py-9 text-center">
    <BookOpenText className="mx-auto mb-3 text-muted" size={27}/>
    <p className="text-sm font-semibold text-ink">{en?'No skills match this view':'표시할 스킬이 없습니다'}</p>
    <p className="mt-1 text-xs text-muted">{en?'Create one above or import from the catalog below.':'직접 만들거나 아래 카탈로그에서 가져올 수 있습니다.'}</p>
   </div>}
  </section>

  <section aria-label={en?'Discover external skills':'외부 스킬 탐색'}>
   <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
    <h3 className="flex items-center gap-2 text-base font-bold text-ink"><Upload size={18}/>{en?'Discover and import':'찾아서 가져오기'}</h3>
    <span className="text-xs text-muted">{discovered.length} {en?'available':'개 가져올 수 있음'}</span>
   </div>
   <div className="mb-4 rounded-xl border border-divider bg-canvas p-3 sm:p-4">
    <label className="mb-2 block text-xs font-semibold text-ink" htmlFor="skill-repo-url">{en?'GitHub repository or skill folder URL':'GitHub 저장소 또는 스킬 폴더 주소'}</label>
    <div className="flex flex-wrap gap-2">
     <div className="min-w-[220px] flex-1"><TextInput id="skill-repo-url" value={repo}
      onChange={e=>setRepo(e.target.value)}
      placeholder="https://github.com/owner/repo/tree/main/skills/my-skill"/></div>
     <Button variant="secondary" disabled={busy||!repo.trim()}
      onClick={()=>void act(()=>post('/api/skills/import-repo',{repo:repo.trim()}),en?'Imported as inactive drafts for review.':'비활성 초안으로 가져왔습니다.')}>
      <Upload size={15}/>{en?'Import repository':'GitHub 가져오기'}
     </Button>
    </div>
    <p className="mt-2 flex items-start gap-1 text-xs text-muted"><ShieldCheck size={14} className="shrink-0"/>
     {en?'Imported procedures cannot execute tools or hooks until reviewed. A changed package requires another review.':
      '가져온 스킬은 검토 전 실행되지 않습니다. 스킬이나 관련 파일이 변경되면 다시 승인해야 합니다.'}
    </p>
   </div>
   {catalog.value.truncated&&<p role="status" className="mb-3 text-xs text-muted">{en?'Catalog scan reached its safety limit.':'스킬 탐색이 안전 한도에 도달했습니다.'}</p>}
   <div className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">
    {discovered.map(item=><article key={item.id} className="flex min-w-0 flex-col rounded-2xl border border-divider bg-surface p-4">
     <div className="mb-2 flex items-start justify-between gap-3">
      <h4 className="min-w-0 break-words font-semibold text-ink">{item.name}</h4>
      <span className="shrink-0 rounded-md bg-canvas px-2 py-1 text-[10px] font-semibold text-muted">{sourceLabel(item)}</span>
     </div>
     <p className="mb-3 line-clamp-3 break-words text-sm leading-5 text-muted">{item.description||item.source}</p>
     {item.kind==='claude-command'&&<p className="mb-3 text-xs text-muted">
      {en?'Legacy Claude command will become a disabled Skill, never an executable hook.':'기존 Claude 명령은 실행 훅이 아닌 비활성 스킬로 변환됩니다.'}
     </p>}
     <div className="mt-auto border-t border-divider pt-3">
      <Button size="sm" variant="secondary" disabled={busy}
       onClick={()=>void act(()=>post('/api/skill-catalog/import',{id:item.id}),en?'Skill imported for review.':'검토할 스킬을 가져왔습니다.')}>
       <Plus size={15}/>{en?'Add to library':'라이브러리에 추가'}
      </Button>
     </div>
    </article>)}
   </div>
   {!discovered.length&&<div className="rounded-xl border border-dashed border-divider p-5 text-center text-xs text-muted">
    {en?'No additional matching skills. You can import one from GitHub above.':'추가로 일치하는 스킬이 없습니다. 위에서 GitHub 주소로 가져올 수 있습니다.'}
   </div>}
  </section>
 </section>
}
