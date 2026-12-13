// Standard Claude Code / OpenAI Codex marketplace manifests: browse a
// repository's .claude-plugin/marketplace.json or plugin.json and install the
// SKILL.md bundles it declares. Nothing is installed before the user asks.
import {useState} from 'react'
import {
 Blocks,BadgeCheck,Check,ExternalLink,FileCode2,LoaderCircle,PackagePlus,Search,Sparkles,
} from 'lucide-react'
import {get,post} from '../../api'
import {Button,TextInput} from '../../components/Primitives'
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
 plugins:Entry[];
}
type Install={status:'running'|'done'|'error';message:string}

const suggestions=['anthropics/claude-code']

export function StandardMarket(){
 const english=useLocale()==='en'
 const [source,setSource]=useState('')
 const [manifest,setManifest]=useState<Manifest|null>(null)
 const [error,setError]=useState('')
 const [loading,setLoading]=useState(false)
 const [installs,setInstalls]=useState<Record<string,Install>>({})
 const plugins=useRemote<{plugins?:{packageName?:string;name?:string}[]}>('/api/plugins/host/plugins',{plugins:[]},false)

 const load=async(value=source)=>{
  const target=value.trim()
  if(!target||loading)return
  setLoading(true);setError('');setManifest(null)
  try{setManifest(await get<Manifest>('/api/market/manifests?source='+encodeURIComponent(target)))}
  catch(e){setError((e as Error).message)}
  finally{setLoading(false)}
 }
 const install=async(entry:Entry)=>{
  const repo=entry.repo||manifest?.repo||''
  if(!repo)return
  const key=entry.name
  setInstalls(current=>({...current,[key]:{status:'running',message:english?'Cloning and importing skills…':'저장소를 받아 스킬을 가져오는 중…'}}))
  try{
   const result=await post<{installed?:{name?:string}[]}>('/api/market/install',{repo,path:entry.path||manifest?.path||'',ref:entry.ref||''})
   const names=(result.installed||[]).map(skill=>skill.name).filter(Boolean)
   setInstalls(current=>({...current,[key]:{status:'done',message:names.length?(english?'Added: ':'추가됨: ')+names.join(', '):(english?'Installed':'설치 완료')}}))
   void plugins.reload()
  }catch(e){
   setInstalls(current=>({...current,[key]:{status:'error',message:(e as Error).message}}))
  }
 }
 const installed=plugins.value.plugins?.length||0

 return <section aria-label={english?'Claude and Codex marketplace':'Claude·Codex 표준 마켓'} className="mb-6 rounded-2xl border border-divider bg-surface-soft p-4">
  <div className="flex flex-wrap items-start justify-between gap-3">
   <div className="min-w-0">
    <h2 className="m-0 flex items-center gap-2 text-ui-body font-bold text-ink"><Sparkles size={17} className="text-brand"/>{english?'Claude · Codex marketplace':'Claude · Codex 표준 마켓'}</h2>
    <p className="mt-1.5 max-w-2xl text-ui-xs leading-5 text-muted">{english?'Reads a repository’s .claude-plugin/marketplace.json, marketplace.json or plugin.json (or a direct manifest URL) and installs the SKILL.md bundles it declares as skills. Skills, commands and agents are shown before you install anything.':'저장소의 .claude-plugin/marketplace.json·marketplace.json·plugin.json(또는 마켓 파일 주소)을 읽어, 선언된 SKILL.md 스킬 묶음을 스킬로 설치합니다. 설치 전에 포함된 스킬·명령·에이전트를 표시합니다.'}</p>
   </div>
   {installed>0&&<span className="rounded-md bg-surface px-2 py-1 text-ui-micro text-muted">{english?'Host plugins':'호스트 플러그인'} {installed}</span>}
  </div>
  <form className="mt-3 flex flex-wrap items-center gap-2" onSubmit={event=>{event.preventDefault();void load()}}>
   <div className="min-w-0 flex-1">
    <TextInput aria-label={english?'Marketplace repository or manifest URL':'마켓 저장소 또는 마켓 파일 주소'}
     value={source} onChange={event=>setSource(event.target.value)}
     placeholder="owner/repo · https://github.com/owner/repo · https://…/marketplace.json"
     spellCheck={false} autoComplete="off"/>
   </div>
   <Button type="submit" variant="primary" size="sm" disabled={loading||!source.trim()||source.trim().length>500}>
    {loading?<LoaderCircle size={14} className="animate-spin"/>:<Search size={14}/>}{english?'Load':'불러오기'}
   </Button>
  </form>
  <div className="mt-2 flex flex-wrap items-center gap-1.5 text-ui-micro text-muted">
   <span>{english?'Try':'예시'}</span>
   {suggestions.map(name=><Button key={name} size="sm" variant="ghost" onClick={()=>{setSource(name);void load(name)}}>{name}</Button>)}
   <a href="https://docs.claude.com/en/docs/claude-code/plugin-marketplaces" target="_blank" rel="noopener noreferrer" className="ml-auto inline-flex items-center gap-1 font-semibold text-brand-hover hover:underline">
    {english?'Manifest format':'마켓 파일 형식'}<ExternalLink size={11}/>
   </a>
  </div>
  <Notice message={error}/>
  {manifest&&<div className="mt-4 grid gap-3">
   <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-divider bg-surface px-3 py-2">
    <div className="min-w-0">
     <p className="m-0 flex flex-wrap items-center gap-2 text-ui-xs font-bold text-ink-soft">
      <Blocks size={14}/>{manifest.name||manifest.repo||manifest.manifestUrl}
      <span className="rounded bg-brand-subtle px-1.5 py-0.5 text-ui-micro font-semibold text-brand-hover">{manifest.kind}</span>
      {manifest.owner&&<span className="text-ui-micro font-normal text-muted">{manifest.owner}</span>}
     </p>
     {manifest.description&&<p className="mt-1 text-ui-micro leading-5 text-muted">{manifest.description}</p>}
    </div>
    {manifest.manifestUrl&&<a href={manifest.manifestUrl} target="_blank" rel="noopener noreferrer" className="inline-flex items-center gap-1 text-ui-micro font-semibold text-brand-hover hover:underline">
     <FileCode2 size={12}/>{english?'Manifest':'마켓 파일'}<ExternalLink size={10}/>
    </a>}
   </div>
   <div className="grid grid-cols-1 gap-2 lg:grid-cols-2">
    {manifest.plugins.map(entry=>{
     const state=installs[entry.name]
     const installable=Boolean(entry.repo||manifest.repo)
     return <div key={entry.name} className="flex min-w-0 flex-col gap-2 rounded-xl border border-divider bg-surface p-3">
      <div className="flex items-start justify-between gap-2">
       <div className="min-w-0">
        <h3 className="m-0 flex flex-wrap items-center gap-1.5 break-words text-ui-sm font-bold text-ink">
         {entry.displayName||entry.name}
         {entry.version&&<span className="rounded bg-surface-warm px-1.5 py-0.5 text-ui-micro font-semibold text-muted-strong">v{entry.version}</span>}
         {Boolean(entry.mcpServers)&&<span className="inline-flex items-center gap-0.5 rounded bg-emerald-50 px-1.5 py-0.5 text-ui-micro font-semibold text-emerald-700" title={english?'Declares MCP servers':'MCP 서버 선언'}><BadgeCheck size={10}/>MCP</span>}
        </h3>
        <p className="mt-1 text-ui-micro text-muted">{[entry.author,entry.category,...(entry.tags||[])].filter(Boolean).join(' · ')}</p>
       </div>
       <Button size="sm" variant={state?.status==='done'?'secondary':'primary'} disabled={!installable||state?.status==='running'||state?.status==='done'} onClick={()=>void install(entry)}>
        {state?.status==='running'?<LoaderCircle size={12} className="animate-spin"/>:state?.status==='done'?<Check size={12}/>:<PackagePlus size={12}/>}
        {state?.status==='running'?(english?'Installing':'설치 중'):state?.status==='done'?(english?'Installed':'설치됨'):(english?'Install':'설치')}
       </Button>
      </div>
      {entry.description&&<p className="line-clamp-3 text-ui-xs leading-5 text-muted-strong">{entry.description}</p>}
      <div className="mt-auto flex flex-wrap items-center gap-1.5 text-ui-micro">
       {entry.skills&&<span className="rounded bg-surface-soft px-1.5 py-0.5 text-muted-strong">{english?'Skills':'스킬'}</span>}
       {entry.commands&&<span className="rounded bg-surface-soft px-1.5 py-0.5 text-muted-strong">{english?'Commands':'명령'}</span>}
       {entry.agents&&<span className="rounded bg-surface-soft px-1.5 py-0.5 text-muted-strong">{english?'Agents':'에이전트'}</span>}
       <details className="ml-auto min-w-0 text-muted">
        <summary className="cursor-pointer select-none font-semibold">{english?'Source':'원문'}</summary>
        <div className="mt-1 grid gap-0.5 rounded bg-surface-soft p-1.5">
         <span className="break-all">{(entry.repo||manifest.repo||'')+(entry.path?'/'+entry.path:'')}</span>
         {(entry.homepage||entry.repository)&&<a href={entry.homepage||entry.repository} target="_blank" rel="noopener noreferrer" className="inline-flex items-center gap-1 font-semibold text-brand-hover">{[entry.repository,entry.homepage].filter(Boolean)[0]}<ExternalLink size={10}/></a>}
        </div>
       </details>
      </div>
      {state&&state.status!=='running'&&<p role={state.status==='error'?'alert':'status'} className={'break-words rounded-lg px-2 py-1.5 text-ui-micro leading-5 '+(state.status==='error'?'bg-rose-50 text-rose-700':'bg-emerald-50 text-emerald-700')}>{state.message}</p>}
     </div>
    })}
   </div>
  </div>}
 </section>
}
