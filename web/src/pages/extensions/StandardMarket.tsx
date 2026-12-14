// Standard plugin marketplaces: a repository's Claude Code
// (.claude-plugin/marketplace.json) or OpenAI Codex
// (.agents/plugins/marketplace.json) manifest, or one plugin.json, is read
// through the engine and installed from here. Nothing is listed before the
// repository is read, and nothing is installed before the button is pressed.
import {useState} from 'react'
import {Blocks,Check,ExternalLink,LoaderCircle,PackagePlus,Search,Trash2} from 'lucide-react'
import {get,post} from '../../api'
import {bundleRecords,removeBundle,type BundleRecord} from './catalog/marketBundle'
import {Button,TextInput} from '../../components/Primitives'
import {installStatusClass,marketLabelClass,marketLinkClass,marketMetaClass} from './catalog/uiClasses'
import {Notice,useRemote,Folded} from '../../components/UI'
import {useLocale} from '../../i18n'
import {tx} from '../../i18n/uiExtra'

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
 useLocale()
 const [source,setSource]=useState('')
 const [manifest,setManifest]=useState<Manifest|null>(null)
 const [error,setError]=useState('')
 const [loading,setLoading]=useState(false)
 const [installs,setInstalls]=useState<Record<string,Install>>({})
 const [filter,setFilter]=useState('')
 const skills=useRemote<BundleRecord[]>('/api/skills',[])
 const servers=useRemote<BundleRecord[]>('/api/mcp',[])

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
  setInstalls(current=>({...current,[key]:{status:'running',message:tx('stdmarket.reading.the.plugin.7a2f9b')}}))
  try{
   const result=await post<{installed?:{name?:string}[];mcp?:{name?:string;enabled?:boolean;setupRequired?:string[]|null}[]}>('/api/market/install',{repo,path:entry.path||manifest?.path||'',ref:entry.ref||''})
   const names=(result.installed||[]).map(skill=>skill.name).filter(Boolean)
   const serverNames=(result.mcp||[]).map(server=>server.name).filter(Boolean)
   const parts=[...names,...serverNames.map(name=>(tx('stdmarket.tool.e9c4e4'))+name)]
   setInstalls(current=>({...current,[key]:{status:'done',message:parts.length?(tx('stdmarket.added.3bd835'))+parts.join(', '):(tx('stdmarket.installed.65cb33'))}}))
   await Promise.all([skills.reload(),servers.reload()]);onInstalled()
  }catch(e){
   setInstalls(current=>({...current,[key]:{status:'error',message:(e as Error).message}}))
  }
 }
 const entryTarget=(entry:Entry)=>({repo:entry.repo||manifest?.repo||'',path:entry.path||manifest?.path||''})
 const entryInstalled=(entry:Entry)=>{
  const {repo,path}=entryTarget(entry)
  return Boolean(repo)&&(bundleRecords(skills.value,repo,path).length>0||bundleRecords(servers.value,repo,path).length>0)
 }
 const remove=async(entry:Entry)=>{
  const {repo,path}=entryTarget(entry)
  if(!repo)return
  const key=entry.name
  setInstalls(current=>({...current,[key]:{status:'running',message:tx('skilllib.remove.d4be5a')}}))
  try{
   await removeBundle(skills.value,servers.value,repo,path)
   setInstalls(current=>({...current,[key]:{status:'done',message:tx('skilllib.remove.d4be5a')}}))
   await Promise.all([skills.reload(),servers.reload()]);onInstalled()
  }catch(e){
   setInstalls(current=>({...current,[key]:{status:'error',message:(e as Error).message}}))
  }
 }
 const installed=new Set([...skills.value,...servers.value]
  .filter(record=>record.sourceRepo)
  .map(record=>record.sourceRepo+'\n'+(record.sourcePath||''))).size
 const needle=filter.trim().toLowerCase()
 const visible=(manifest?.plugins||[]).filter(entry=>entry.resolved&&(entry.repo||manifest?.repo)).filter(entry=>!needle||
  [entry.name,entry.displayName,entry.description,entry.category,...(entry.tags||[])].join(' ').toLowerCase().includes(needle))

 return <section aria-label={tx('stdmarket.standard.marketplaces.5ca757')} className="rounded-2xl border border-divider bg-white p-3 sm:p-4">
  {!manifest&&<p className="m-0 text-ui-xs text-muted">{tx('stdmarket.ask.in.chat.to.connect.4b18a1')}</p>}
  <Folded className="mt-2" label={tx('stdmarket.add.by.address.d83903')}>
  <form className="mt-3 flex flex-wrap items-center gap-2" onSubmit={event=>{event.preventDefault();void load(source)}}>
   <span className={marketLabelClass+' shrink-0 whitespace-nowrap'}><Blocks size={15}/>{tx('stdmarket.external.marketplace.f702d3')}</span>
   <TextInput aria-label={tx('stdmarket.marketplace.repository.or.manifest.url.192aa8')}
    value={source} onChange={event=>setSource(event.target.value)}
    placeholder={tx('stdmarket.paste.a.marketplace.repository.address.e85de9')}
    spellCheck={false} autoComplete="off" className="min-h-8 min-w-0 flex-[1_1_260px]"/>
   <Button type="submit" variant="secondary" size="sm" disabled={loading||!source.trim()||source.trim().length>500}>
    {loading?<LoaderCircle size={14} className="animate-spin"/>:<Search size={14}/>}{tx('stdmarket.load.b2ad33')}
   </Button>
   {installed>0&&<span className={marketMetaClass+' shrink-0'}>{tx('stdmarket.installed.plugins.cbfb64')}</span>}
  </form></Folded>
  {error&&<Notice message={error}/>}
  {manifest&&<div className="mt-3">
   <div className="flex flex-wrap items-center gap-2 text-ui-xs">
    <strong className="min-w-0 [overflow-wrap:anywhere]">{manifest.name||manifest.repo||manifest.manifestUrl}</strong>
    <span className="rounded bg-brand-subtle px-1.5 py-px text-ui-tiny font-[650] text-brand-hover">{manifest.kind==='marketplace'?(tx('stdmarket.marketplace.339c47')):(tx('stdmarket.plugin.4e1c2f'))}</span>
    {manifest.owner&&<span className={marketMetaClass}>{manifest.owner}</span>}
    {manifest.repoUrl&&<a href={manifest.repoUrl} target="_blank" rel="noopener noreferrer" className={marketLinkClass}>
     {tx('stdmarket.repository.46699f')}<ExternalLink size={11}/>
    </a>}
    <span className="ml-auto flex items-center gap-2">
     <TextInput aria-label={tx('stdmarket.filter.plugins.in.this.market.09ff12')}
      value={filter} onChange={event=>setFilter(event.target.value)}
      placeholder={tx('stdmarket.filter.38047c')} className="min-h-8 w-36"/>
     <Button size="sm" variant="ghost" onClick={()=>setManifest(null)}>{tx('sdkreg.close.3ea43d')}</Button>
    </span>
   </div>
   {manifest.description&&<p className="mt-1.5 line-clamp-2 text-ui-tiny leading-normal text-muted">{manifest.description}</p>}
   <div className="mt-3 grid grid-cols-[repeat(auto-fill,minmax(250px,1fr))] gap-3">
    {visible.map(entry=>{
     const state=installs[entry.name]
     const isInstalled=entryInstalled(entry)
     return <article key={entry.name} className="flex min-w-0 flex-col gap-2 rounded-xl border border-divider bg-surface-raised p-3.5">
      <div className="flex min-w-0 items-baseline gap-1.5">
       <strong className="min-w-0 break-words text-ui-xs font-[650]">{entry.displayName||entry.name}</strong>
       {entry.author&&<span className={marketMetaClass+' ml-auto shrink-0'}>{entry.author}</span>}
      </div>
      {entry.description&&<p className="line-clamp-3 text-ui-tiny leading-[1.5] text-muted">{entry.description}</p>}
      <div className="flex flex-wrap gap-1">
       {entry.category&&<span className={kindChipClass}>{entry.category}</span>}
       {(entry.tags||[]).slice(0,3).map(tag=><span key={tag} className={kindChipClass}>{tag}</span>)}
       {entry.skills&&<span className={kindChipClass}>{tx('stdmarket.skills.a691e4')}</span>}
       {entry.commands&&<span className={kindChipClass}>{tx('stdmarket.commands.4cb13f')}</span>}
       {entry.agents&&<span className={kindChipClass}>{tx('agents.nav')}</span>}
       {Boolean(entry.mcpServers)&&<span className={kindChipClass}>{tx('stdmarket.tools.465eb4')}</span>}
      </div>
      <div className="flex items-center justify-end gap-2 border-t border-divider-soft pt-2.5">
       {state&&state.status!=='running'&&<small role={state.status==='error'?'alert':'status'} className={'min-w-0 break-words text-right '+installStatusClass(state.status==='error')}>{state.message}</small>}
       {isInstalled&&<Button size="sm" variant="ghost"
        disabled={state?.status==='running'}
        onClick={()=>void remove(entry)}>
        <Trash2 size={12}/>{tx('skilllib.remove.d4be5a')}
       </Button>}
       <Button size="sm" variant={isInstalled?'secondary':'primary'}
        disabled={state?.status==='running'||isInstalled}
        onClick={()=>void install(entry)}>
        {state?.status==='running'?<LoaderCircle size={12} className="animate-spin"/>:isInstalled?<Check size={12}/>:<PackagePlus size={12}/>}
        {state?.status==='running'?(tx('stdmarket.installing.9604c3')):isInstalled?(tx('stdmarket.installed.e5ae73')):(tx('stdmarket.install.2371e8'))}
       </Button>
      </div>
     </article>
    })}
   </div>
   {!visible.length&&<p role="status" className="p-4 text-center text-ui-xs text-muted">{tx('stdmarket.no.plugins.match.the.filter.43d126')}</p>}
  </div>}
 </section>
}
