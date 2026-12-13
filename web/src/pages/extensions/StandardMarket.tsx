// Standard plugin marketplaces: a repository's Claude Code
// (.claude-plugin/marketplace.json) or OpenAI Codex
// (.agents/plugins/marketplace.json) manifest, or one plugin.json, is read
// through the engine and installed from here. Nothing is listed before the
// repository is read, and nothing is installed before the button is pressed.
import {useState} from 'react'
import {Blocks,Check,ExternalLink,LoaderCircle,PackagePlus,Search} from 'lucide-react'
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
 source?:string;plugins:Entry[];
}
type Install={status:'running'|'done'|'error';message:string}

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

 return <section aria-label={en?'Standard marketplaces':'표준 마켓'} className="plugin-source">
  <form className="plugin-source__bar" onSubmit={event=>{event.preventDefault();void load(source)}}>
   <span className="plugin-source__label"><Blocks size={15}/>{en?'Claude · Codex marketplace':'Claude · Codex 표준 마켓'}</span>
   <TextInput aria-label={en?'Marketplace repository or manifest URL':'마켓 저장소 또는 마켓 파일 주소'}
    value={source} onChange={event=>setSource(event.target.value)}
    placeholder={en?'owner/repo · https://github.com/owner/repo · https://…/marketplace.json':'owner/repo · https://github.com/owner/repo · https://…/marketplace.json'}
    spellCheck={false} autoComplete="off" className="plugin-source__input"/>
   <Button type="submit" variant="secondary" size="sm" disabled={loading||!source.trim()||source.trim().length>500}>
    {loading?<LoaderCircle size={14} className="animate-spin"/>:<Search size={14}/>}{en?'Load':'불러오기'}
   </Button>
   {installed>0&&<span className="plugin-source__count">{en?'host plugins':'호스트 플러그인'} {installed}</span>}
  </form>
  {error&&<Notice message={error}/>}
  {manifest&&<div className="plugin-source__result">
   <div className="plugin-source__head">
    <strong>{manifest.name||manifest.repo||manifest.manifestUrl}</strong>
    <span className="plugin-source__kind">{manifest.kind}</span>
    {manifest.owner&&<span className="plugin-source__meta">{manifest.owner}</span>}
    <span className="plugin-source__meta">{manifest.plugins.length}{en?' plugins':'개 플러그인'}</span>
    {manifest.repoUrl&&<a href={manifest.repoUrl} target="_blank" rel="noopener noreferrer" className="plugin-source__link">
     {en?'Repository':'저장소'}<ExternalLink size={11}/>
    </a>}
    <Button size="sm" variant="ghost" className="ml-auto" onClick={()=>setManifest(null)}>{en?'Close':'닫기'}</Button>
   </div>
   {manifest.description&&<p className="plugin-source__summary">{manifest.description}</p>}
   <table className="plugin-source__table">
    <thead><tr>
     <th>{en?'Plugin':'플러그인'}</th>
     <th>{en?'Contains':'구성'}</th>
     <th>{en?'Install':'설치'}</th>
    </tr></thead>
    <tbody>
     {manifest.plugins.map(entry=>{
      const state=installs[entry.name]
      const installable=Boolean(entry.resolved&&(entry.repo||manifest.repo))
      return <tr key={entry.name}>
       <td className="plugin-source__name-cell">
        <strong>{entry.displayName||entry.name}</strong>
        {entry.version&&<span className="plugin-source__meta">v{entry.version}</span>}
        {entry.description&&<small>{entry.description}</small>}
       </td>
       <td className="plugin-source__kinds">
        {entry.skills&&<span>Skills</span>}
        {entry.commands&&<span>Commands</span>}
        {entry.agents&&<span>Agents</span>}
        {Boolean(entry.mcpServers)&&<span>MCP</span>}
        {!entry.skills&&!entry.commands&&!entry.agents&&!entry.mcpServers&&<span>—</span>}
       </td>
       <td className="plugin-source__action-cell">
        <Button size="sm" variant={state?.status==='done'?'secondary':'primary'}
         disabled={!installable||state?.status==='running'||state?.status==='done'}
         onClick={()=>void install(entry)}>
         {state?.status==='running'?<LoaderCircle size={12} className="animate-spin"/>:state?.status==='done'?<Check size={12}/>:<PackagePlus size={12}/>}
         {state?.status==='running'?(en?'Installing':'설치 중'):state?.status==='done'?(en?'Installed':'설치됨'):(en?'Install':'설치')}
        </Button>
        {state&&state.status!=='running'&&<small role={state.status==='error'?'alert':'status'} className={state.status==='error'?'plugin-source__error':'plugin-source__done'}>{state.message}</small>}
       </td>
      </tr>
     })}
    </tbody>
   </table>
  </div>}
 </section>
}
