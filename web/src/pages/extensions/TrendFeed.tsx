// The curated Korean AI trend feed from dominionai.kr, read through the engine's
// cached proxy. Rows stay compact so the marketplace grid above keeps the room;
// a repository item can still be added as a skill from its row.
import {useMemo,useState} from 'react'
import {Check,ExternalLink,LoaderCircle,Plus,RefreshCcw,Sparkles} from 'lucide-react'
import {post} from '../../api'
import {Button} from '../../components/Primitives'
import {useRemote} from '../../components/UI'
import {useLocale} from '../../i18n'

type Item={id:string;cat:string;catLabel:string;date:string;title:string;summary:string;meta?:string;stars?:number|null;url:string;urlLabel?:string;source?:string}
type Feed={generatedAt?:string;checkedWindow?:string;stale?:boolean;items?:Item[]}
type Install={status:'running'|'done'|'error';message:string}

function githubRepo(url:string){
 try{
  const parsed=new URL(url)
  if(parsed.hostname!=='github.com'&&parsed.hostname!=='www.github.com')return ''
  const parts=parsed.pathname.split('/').filter(Boolean)
  if(parts.length<2)return ''
  return parts[0]+'/'+parts[1].replace(/\.git$/,'')
 }catch{return ''}
}

export function TrendFeed(){
 const en=useLocale()==='en'
 const feed=useRemote<Feed>('/api/market/ai-trends',{items:[]},false)
 const [expanded,setExpanded]=useState(false)
 const [installs,setInstalls]=useState<Record<string,Install>>({})
 const items=feed.value.items||[]
 const visible=useMemo(()=>expanded?items:items.slice(0,6),[items,expanded])
 const install=async(item:Item)=>{
  const repo=githubRepo(item.url)
  if(!repo)return
  setInstalls(current=>({...current,[item.id]:{status:'running',message:en?'Adding skills…':'스킬 추가 중…'}}))
  try{
   const result=await post<{installed?:{name?:string}[]}>('/api/market/install',{repo})
   const names=(result.installed||[]).map(skill=>skill.name).filter(Boolean)
   setInstalls(current=>({...current,[item.id]:{status:'done',message:names.length?(en?'Added: ':'추가됨: ')+names.join(', '):(en?'Added':'추가 완료')}}))
  }catch(e){
   setInstalls(current=>({...current,[item.id]:{status:'error',message:(e as Error).message}}))
  }
 }
 return <section aria-label={en?'AI trends':'AI 트렌드'} className="plugin-trend">
  <div className="plugin-trend__bar">
   <span className="plugin-trend__label"><Sparkles size={15}/>{en?'AI trends':'AI 트렌드'} · dominionai.kr</span>
   {feed.value.generatedAt&&<span className="plugin-trend__meta">{en?'updated':'갱신'} {feed.value.generatedAt.slice(5,16).replace('T',' ')}</span>}
   {feed.value.stale&&<span className="plugin-trend__meta">{en?'cached copy':'캐시된 사본'}</span>}
   {feed.loading&&<LoaderCircle size={14} className="animate-spin"/>}
   <Button size="sm" variant="ghost" className="ml-auto" disabled={feed.loading} onClick={()=>void feed.reload()} aria-label={en?'Refresh trends':'트렌드 새로고침'}>
    <RefreshCcw size={13}/>{en?'Refresh':'새로고침'}
   </Button>
   {items.length>6&&<Button size="sm" variant="ghost" onClick={()=>setExpanded(value=>!value)}>
    {expanded?(en?'Show less':'접기'):(en?'Show all':'전체 ')+items.length}
   </Button>}
  </div>
  {feed.error&&!items.length&&<p className="plugin-trend__empty">{en?'The trend feed is not reachable right now.':'트렌드 피드를 불러오지 못했습니다.'}</p>}
  {visible.length>0&&<table className="plugin-trend__table">
   <tbody>
    {visible.map(item=>{
     const repo=githubRepo(item.url)
     const state=installs[item.id]
     return <tr key={item.id}>
      <td className="plugin-trend__cat">{item.catLabel}</td>
      <td className="plugin-trend__text">
       <a href={item.url} target="_blank" rel="noopener noreferrer" className="plugin-trend__title">{item.title}</a>
       <small>{item.summary}</small>
      </td>
      <td className="plugin-trend__date">{item.date}</td>
      <td className="plugin-trend__action">
       {repo?<Button size="sm" variant="ghost" disabled={state?.status==='running'||state?.status==='done'} onClick={()=>void install(item)}>
        {state?.status==='running'?<LoaderCircle size={12} className="animate-spin"/>:state?.status==='done'?<Check size={12}/>:<Plus size={12}/>}
        {state?.status==='done'?(en?'Added':'추가됨'):(en?'Add as skill':'스킬로 추가')}
       </Button>:<a href={item.url} target="_blank" rel="noopener noreferrer" className="plugin-trend__link">{item.urlLabel||item.source||'원문'}<ExternalLink size={11}/></a>}
       {state&&state.status!=='running'&&<small role={state.status==='error'?'alert':'status'} className={state.status==='error'?'plugin-source__error':'plugin-source__done'}>{state.message}</small>}
      </td>
     </tr>
    })}
   </tbody>
  </table>}
 </section>
}
