// Standard plugin marketplaces: a repository's Claude Code
// (.claude-plugin/marketplace.json) or OpenAI Codex
// (.agents/plugins/marketplace.json) manifest, or one plugin.json, is read
// through the engine and installed from here. Nothing is listed before the
// repository is read, and nothing is installed before the button is pressed.
import {useState} from 'react'
import {Blocks,Check,ExternalLink,LoaderCircle,PackagePlus,Search} from 'lucide-react'
import {get,post} from '../../api'
import {Button,TextInput} from '../../components/Primitives'
import {installStatusClass,marketLabelClass,marketLinkClass,marketMetaClass} from './catalog/uiClasses'
import {Notice,useRemote} from '../../components/UI'
import {useLocale} from '../../i18n'

type Entry={
 name:string;displayName?:string;description?:string;version?:string;author?:string;
 category?:string;tags?:string[];homepage?:string;repository?:string;
 repo?:string|null;path?:string;ref?:string;resolved?:boolean;
 skills?:boolean;commands?:boolean;agents?:boolean;mcpServers?:unknown;
}
type Manifest={
 kind:'marketplace'|'plugin';name?:string;owner?:string;description?:string;
 repo?:string|null;repoUrl?:string|null;path?:string;manifestUrl?:string;
 source?:string;plugins:Entry[];
}
type Install={status:'running'|'done'|'error';message:string}
const kindChipClass='rounded bg-surface-warm px-[5px] py-px text-ui-micro text-ink-warm'

export function StandardMarket({onInstalled}:{onInstalled:()=>void}){
 const en=useLocale()==='en'
 const [source,setSource]=useState('')
 const [manifest,setManifest]=useState<Manifest|null>(null)
 const [error,setError]=useState('')
 const [loading,setLoading]=useState(false)
 const [installs,setInstalls]=useState<Record<string,Install>>({})
 const [filter,setFilter]=useState('')
 const plugins=useRemote<{plugins?:{packageName?:string;name?:string}[]}>('/api/plugins/host/plugins',{plugins:[]},false)

 const load=async(value:string)=>{
  const target=value.trim()
  if(!target||loading)return
  setLoading(true);setError('');setManifest(null);setFilter('')
  try{setManifest(await get<Manifest>('/api/market/manifests?source='+encodeURIComponent(target)))}
  catch(e){setError((e as Error).message)}
  finally{setLoading(false)}
 }
 const install=async(entry:Entry)=>{
  const repo=entry.repo||manifest?.repo||''
  if(!repo)return
  const key=entry.name
  setInstalls(current=>({...current,[key]:{status:'running',message:en?'Reading the plugin…':'플러그인을 읽는 중…'}}))
  try{
   const result=await post<{installed?:{name?:string}[];mcp?:{name?:string;enabled?:boolean;setupRequired?:string[]|null}[]}>('/api/market/install',{repo,path:entry.path||manifest?.path||'',ref:entry.ref||''})
   const names=(result.installed||[]).map(skill=>skill.name).filter(Boolean)
   const servers=(result.mcp||[]).map(server=>server.name).filter(Boolean)
   const parts=[...names,...servers.map(name=>(en?'Tool · ':'연결 도구 · ')+name)]
   setInstalls(current=>({...current,[key]:{status:'done',message:parts.length?(en?'Added: ':'추가됨: ')+parts.join(', '):(en?'Installed':'설치 완료')}}))
   void plugins.reload();onInstalled()
  }catch(e){
   setInstalls(current=>({...current,[key]:{status:'error',message:(e as Error).message}}))
  }
 }
 const installed=plugins.value.plugins?.length||0
 const needle=filter.trim().toLowerCase()
 const visible=(manifest?.plugins||[]).filter(entry=>entry.resolved&&(entry.repo||manifest?.repo)).filter(entry=>!needle||
  [entry.name,entry.displayName,entry.description,entry.category,...(entry.tags||[])].join(' ').toLowerCase().includes(needle))

 return <section aria-label={en?'Standard marketplaces':'외부 마켓'} className="rounded-2xl border border-divider bg-white p-3 sm:p-4">
  {!manifest&&<p className="m-0 text-ui-xs text-muted">{en?'Ask in chat to connect a service, or add one by address below.':'연결하고 싶은 서비스를 채팅으로 말해 주세요.'}</p>}
  <details className="mt-2"><summary className="cursor-pointer text-ui-tiny text-muted">{en?'Add by address':'주소로 직접 연결하기'}</summary>
  <form className="mt-3 flex flex-wrap items-center gap-2" onSubmit={event=>{event.preventDefault();void load(source)}}>
   <span className={marketLabelClass+' shrink-0 whitespace-nowrap'}><Blocks size={15}/>{en?'External marketplace':'외부 마켓'}</span>
   <TextInput aria-label={en?'Marketplace repository or manifest URL':'마켓 저장소 또는 마켓 파일 주소'}
    value={source} onChange={event=>setSource(event.target.value)}
    placeholder={en?'Paste a marketplace repository address':'마켓 저장소 주소를 붙여넣으세요'}
    spellCheck={false} autoComplete="off" className="min-h-8 min-w-0 flex-[1_1_260px]"/>
   <Button type="submit" variant="secondary" size="sm" disabled={loading||!source.trim()||source.trim().length>500}>
    {loading?<LoaderCircle size={14} className="animate-spin"/>:<Search size={14}/>}{en?'Load':'불러오기'}
   </Button>
   {installed>0&&<span className={marketMetaClass+' shrink-0'}>{en?'installed plugins':'설치된 플러그인'} {installed}</span>}
  </form></details>
  {error&&<Notice message={error}/>}
  {manifest&&<div className="mt-3">
   <div className="flex flex-wrap items-center gap-2 text-ui-xs">
    <strong className="min-w-0 [overflow-wrap:anywhere]">{manifest.name||manifest.repo||manifest.manifestUrl}</strong>
    <span className="rounded bg-brand-subtle px-1.5 py-px text-ui-tiny font-[650] text-brand-hover">{manifest.kind==='marketplace'?(en?'Marketplace':'마켓'):(en?'Plugin':'플러그인')}</span>
    {manifest.owner&&<span className={marketMetaClass}>{manifest.owner}</span>}
    <span className={marketMetaClass}>{visible.length} / {manifest.plugins.length}{en?' plugins':'개 플러그인'}</span>
    {manifest.repoUrl&&<a href={manifest.repoUrl} target="_blank" rel="noopener noreferrer" className={marketLinkClass}>
     {en?'Repository':'저장소'}<ExternalLink size={11}/>
    </a>}
    <span className="ml-auto flex items-center gap-2">
     <TextInput aria-label={en?'Filter plugins in this market':'이 마켓에서 플러그인 거르기'}
      value={filter} onChange={event=>setFilter(event.target.value)}
      placeholder={en?'Filter':'거르기'} className="min-h-8 w-36"/>
     <Button size="sm" variant="ghost" onClick={()=>setManifest(null)}>{en?'Close':'닫기'}</Button>
    </span>
   </div>
   {manifest.description&&<p className="mt-1.5 line-clamp-2 text-ui-tiny leading-normal text-muted">{manifest.description}</p>}
   <div className="mt-3 grid grid-cols-[repeat(auto-fill,minmax(250px,1fr))] gap-3">
    {visible.map(entry=>{
     const state=installs[entry.name]
     const installable=Boolean(entry.resolved&&(entry.repo||manifest?.repo))
     return <article key={entry.name} className="flex min-w-0 flex-col gap-2 rounded-xl border border-divider bg-surface-raised p-3.5">
      <div className="flex min-w-0 items-baseline gap-1.5">
       <strong className="min-w-0 break-words text-ui-xs font-[650]">{entry.displayName||entry.name}</strong>
       {entry.version&&<span className={marketMetaClass+' shrink-0'}>v{entry.version}</span>}
       {entry.author&&<span className={marketMetaClass+' ml-auto shrink-0'}>{entry.author}</span>}
      </div>
      {entry.description&&<p className="line-clamp-3 text-ui-tiny leading-[1.5] text-muted">{entry.description}</p>}
      <div className="flex flex-wrap gap-1">
       {entry.category&&<span className={kindChipClass}>{entry.category}</span>}
       {(entry.tags||[]).slice(0,3).map(tag=><span key={tag} className={kindChipClass}>{tag}</span>)}
       {entry.skills&&<span className={kindChipClass}>{en?'Skills':'스킬'}</span>}
       {entry.commands&&<span className={kindChipClass}>{en?'Commands':'명령'}</span>}
       {entry.agents&&<span className={kindChipClass}>{en?'Agents':'에이전트'}</span>}
       {Boolean(entry.mcpServers)&&<span className={kindChipClass}>{en?'Tools':'연결 도구'}</span>}
      </div>
      <div className="flex items-center justify-end gap-2 border-t border-divider-soft pt-2.5">
       {state&&state.status!=='running'&&<small role={state.status==='error'?'alert':'status'} className={'min-w-0 break-words text-right '+installStatusClass(state.status==='error')}>{state.message}</small>}
       <Button size="sm" variant={state?.status==='done'?'secondary':'primary'}
        disabled={state?.status==='running'||state?.status==='done'}
        onClick={()=>void install(entry)}>
        {state?.status==='running'?<LoaderCircle size={12} className="animate-spin"/>:state?.status==='done'?<Check size={12}/>:<PackagePlus size={12}/>}
        {state?.status==='running'?(en?'Installing':'설치 중'):state?.status==='done'?(en?'Installed':'설치됨'):(en?'Install':'설치')}
       </Button>
      </div>
     </article>
    })}
   </div>
   {!visible.length&&<p role="status" className="p-4 text-center text-ui-xs text-muted">{en?'No plugins match the filter.':'거르기에 맞는 플러그인이 없습니다.'}</p>}
  </div>}
 </section>
}
