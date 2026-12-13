// Standard plugin marketplaces: a repository's Claude Code
// (.claude-plugin/marketplace.json) or OpenAI Codex
// (.agents/plugins/marketplace.json) manifest, or one plugin.json, is read
// through the engine and installed from here. Nothing is listed before the
// repository is read, and nothing is installed before the button is pressed.
import {useState} from 'react'
import {Blocks,Check,ExternalLink,LoaderCircle,PackagePlus,Search} from 'lucide-react'
import {get,post} from '../../api'
import {Button,DataTable,TextInput} from '../../components/Primitives'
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
const headCellClass='border-b border-divider-soft px-3 py-1.5 text-ui-micro font-[650] uppercase tracking-[0.04em] text-muted last:text-right'
const bodyCellClass='px-3 py-[7px] align-top last:text-right'
const kindChipClass='rounded bg-surface-warm px-[5px] py-px text-ui-micro text-ink-warm'

export function StandardMarket({onInstalled}:{onInstalled:()=>void}){
 const en=useLocale()==='en'
 const [source,setSource]=useState('')
 const [manifest,setManifest]=useState<Manifest|null>(null)
 const [error,setError]=useState('')
 const [loading,setLoading]=useState(false)
 const [installs,setInstalls]=useState<Record<string,Install>>({})
 const plugins=useRemote<{plugins?:{packageName?:string;name?:string}[]}>('/api/plugins/host/plugins',{plugins:[]},false)

 const load=async(value:string)=>{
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
  setInstalls(current=>({...current,[key]:{status:'running',message:en?'Reading the plugin…':'플러그인을 읽는 중…'}}))
  try{
   const result=await post<{installed?:{name?:string}[];mcp?:{name?:string;enabled?:boolean;setupRequired?:string[]|null}[]}>('/api/market/install',{repo,path:entry.path||manifest?.path||'',ref:entry.ref||''})
   const names=(result.installed||[]).map(skill=>skill.name).filter(Boolean)
   const servers=(result.mcp||[]).map(server=>server.name).filter(Boolean)
   const parts=[...names,...servers.map(name=>'MCP · '+name)]
   setInstalls(current=>({...current,[key]:{status:'done',message:parts.length?(en?'Added: ':'추가됨: ')+parts.join(', '):(en?'Installed':'설치 완료')}}))
   void plugins.reload();onInstalled()
  }catch(e){
   setInstalls(current=>({...current,[key]:{status:'error',message:(e as Error).message}}))
  }
 }
 const installed=plugins.value.plugins?.length||0

 return <section aria-label={en?'Standard marketplaces':'표준 마켓'} className="mb-3.5 border-b border-divider pb-3.5">
  <form className="flex flex-wrap items-center gap-2" onSubmit={event=>{event.preventDefault();void load(source)}}>
   <span className={marketLabelClass+' shrink-0 whitespace-nowrap'}><Blocks size={15}/>{en?'Claude · Codex marketplace':'Claude · Codex 표준 마켓'}</span>
   <TextInput aria-label={en?'Marketplace repository or manifest URL':'마켓 저장소 또는 마켓 파일 주소'}
    value={source} onChange={event=>setSource(event.target.value)}
    placeholder={en?'owner/repo · https://github.com/owner/repo · https://…/marketplace.json':'owner/repo · https://github.com/owner/repo · https://…/marketplace.json'}
    spellCheck={false} autoComplete="off" className="min-h-8 min-w-0 flex-[1_1_260px]"/>
   <Button type="submit" variant="secondary" size="sm" disabled={loading||!source.trim()||source.trim().length>500}>
    {loading?<LoaderCircle size={14} className="animate-spin"/>:<Search size={14}/>}{en?'Load':'불러오기'}
   </Button>
   {installed>0&&<span className={marketMetaClass+' shrink-0'}>{en?'host plugins':'호스트 플러그인'} {installed}</span>}
  </form>
  {error&&<Notice message={error}/>}
  {manifest&&<div className="mt-2.5 rounded-xl border border-divider bg-surface-raised">
   <div className="flex flex-wrap items-center gap-2 border-b border-divider px-3 py-2 text-ui-xs">
    <strong className="min-w-0 [overflow-wrap:anywhere]">{manifest.name||manifest.repo||manifest.manifestUrl}</strong>
    <span className="rounded bg-brand-subtle px-1.5 py-px text-ui-tiny font-[650] text-brand-hover">{manifest.kind}</span>
    {manifest.owner&&<span className={marketMetaClass}>{manifest.owner}</span>}
    <span className={marketMetaClass}>{manifest.plugins.length}{en?' plugins':'개 플러그인'}</span>
    {manifest.repoUrl&&<a href={manifest.repoUrl} target="_blank" rel="noopener noreferrer" className={marketLinkClass}>
     {en?'Repository':'저장소'}<ExternalLink size={11}/>
    </a>}
    <Button size="sm" variant="ghost" className="ml-auto" onClick={()=>setManifest(null)}>{en?'Close':'닫기'}</Button>
   </div>
   {manifest.description&&<p className="px-3 pt-2 text-ui-tiny leading-normal text-muted">{manifest.description}</p>}
   <DataTable className="text-ui-xs">
    <thead><tr>
     <th className={headCellClass}>{en?'Plugin':'플러그인'}</th>
     <th className={headCellClass+' max-[860px]:hidden'}>{en?'Contains':'구성'}</th>
     <th className={headCellClass}>{en?'Install':'설치'}</th>
    </tr></thead>
    <tbody className="divide-y divide-divider-soft">
     {manifest.plugins.map(entry=>{
      const state=installs[entry.name]
      const installable=Boolean(entry.resolved&&(entry.repo||manifest.repo))
      return <tr key={entry.name}>
       <td className={bodyCellClass}>
        <strong className="block font-[650]">{entry.displayName||entry.name}</strong>
        {entry.version&&<span className={marketMetaClass+' ml-[5px] font-normal'}>v{entry.version}</span>}
        {entry.description&&<small className="mt-0.5 block text-ui-tiny leading-[1.45] text-muted">{entry.description}</small>}
       </td>
       <td className={bodyCellClass+' flex max-w-[220px] flex-wrap gap-1 max-[860px]:hidden'}>
        {entry.skills&&<span className={kindChipClass}>Skills</span>}
        {entry.commands&&<span className={kindChipClass}>Commands</span>}
        {entry.agents&&<span className={kindChipClass}>Agents</span>}
        {Boolean(entry.mcpServers)&&<span className={kindChipClass}>MCP</span>}
        {!entry.skills&&!entry.commands&&!entry.agents&&!entry.mcpServers&&<span className={kindChipClass}>—</span>}
       </td>
       <td className={bodyCellClass+' whitespace-nowrap'}>
        <Button size="sm" variant={state?.status==='done'?'secondary':'primary'}
         disabled={!installable||state?.status==='running'||state?.status==='done'}
         onClick={()=>void install(entry)}>
         {state?.status==='running'?<LoaderCircle size={12} className="animate-spin"/>:state?.status==='done'?<Check size={12}/>:<PackagePlus size={12}/>}
         {state?.status==='running'?(en?'Installing':'설치 중'):state?.status==='done'?(en?'Installed':'설치됨'):(en?'Install':'설치')}
        </Button>
        {state&&state.status!=='running'&&<small role={state.status==='error'?'alert':'status'} className={'mt-[3px] block text-right '+installStatusClass(state.status==='error')}>{state.message}</small>}
       </td>
      </tr>
     })}
    </tbody>
   </DataTable>
  </div>}
 </section>
}
