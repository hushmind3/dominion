// The AI trend hub: dominionai.kr curation merged with GitHub search and
// Hugging Face models by the engine, quality-gated and accumulated over
// time. Rows stay compact; a repository item can still be added as a skill
// from its row, other hubs just link out.
import {useMemo,useState} from 'react'
import {LoaderCircle,Plus,RefreshCcw,Sparkles,Trash2} from 'lucide-react'
import {post} from '../../api'
import {bundleRecords,removeBundle,type BundleRecord} from './catalog/marketBundle'
import {Button,DataTable} from '../../components/Primitives'
import {installStatusClass,marketLabelClass,marketMetaClass} from './catalog/uiClasses'
import {useRemote} from '../../components/UI'
import {useLocale} from '../../i18n'

type Item={id:string;cat:string;catLabel:string;date:string;title:string;summary:string;meta?:string;stars?:number|null;likes?:number|null;url:string;urlLabel?:string;source?:string;firstSeen?:string;lastSeen?:string}
type SourceStatus={ok:boolean;count:number;error?:string}
type Feed={generatedAt?:string;checkedWindow?:string;stale?:boolean;items?:Item[];sources?:Record<string,SourceStatus>}
const sourceLabel=(source?:string)=>source==='github'?'GitHub':source==='huggingface'?'Hugging Face':'dominionai.kr'
type Install={status:'running'|'done'|'error';message:string}
const cellClass='py-1.5 align-top'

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
 const [refreshes,setRefreshes]=useState(0)
 // The refresh button must reach the hubs, not the 600s cache: an
 // explicit refresh changes the endpoint so the engine refetches.
 const feed=useRemote<Feed>(refreshes?'/api/market/ai-trends?refresh=1&n='+refreshes:'/api/market/ai-trends',{items:[]},false)
 const skills=useRemote<BundleRecord[]>('/api/skills',[])
 const servers=useRemote<BundleRecord[]>('/api/mcp',[])
 const [expanded,setExpanded]=useState(false)
 const [installs,setInstalls]=useState<Record<string,Install>>({})
 const items=feed.value.items||[] // backend order is recency-weighted; raw-score resort would revive stale items
 const visible=useMemo(()=>expanded?items:items.slice(0,6),[items,expanded])
 const installedFrom=(repo:string)=>repo&&(bundleRecords(skills.value,repo).length>0||bundleRecords(servers.value,repo).length>0)
 const install=async(item:Item)=>{
  const repo=githubRepo(item.url)
  if(!repo)return
  setInstalls(current=>({...current,[item.id]:{status:'running',message:en?'Adding skills…':'스킬 추가 중…'}}))
  try{
   const result=await post<{installed?:{name?:string}[]}>('/api/market/install',{repo})
   const names=(result.installed||[]).map(skill=>skill.name).filter(Boolean)
   setInstalls(current=>({...current,[item.id]:{status:'done',message:names.length?(en?'Added: ':'추가됨: ')+names.join(', '):(en?'Added':'추가 완료')}}))
   await Promise.all([skills.reload(),servers.reload()])
  }catch(e){
   setInstalls(current=>({...current,[item.id]:{status:'error',message:(e as Error).message}}))
  }
 }
 const remove=async(item:Item)=>{
  const repo=githubRepo(item.url)
  if(!repo)return
  setInstalls(current=>({...current,[item.id]:{status:'running',message:en?'Removing…':'제거 중…'}}))
  try{
   await removeBundle(skills.value,servers.value,repo)
   setInstalls(current=>({...current,[item.id]:{status:'done',message:en?'Removed':'제거됨'}}))
   await Promise.all([skills.reload(),servers.reload()])
  }catch(e){
   setInstalls(current=>({...current,[item.id]:{status:'error',message:(e as Error).message}}))
  }
 }
 return <section aria-label={en?'AI trends':'AI 트렌드'}>
  <div className="mb-2 flex flex-wrap items-center gap-2">
   <span className={marketLabelClass}><Sparkles size={15}/>{en?'AI trends':'AI 트렌드'} · GitHub · Hugging Face · dominionai.kr</span>
   {feed.value.generatedAt&&<span className={marketMetaClass}>{en?'updated':'갱신'} {feed.value.generatedAt.slice(5,16).replace('T',' ')}</span>}
   {feed.value.stale&&<span className={marketMetaClass}>{en?'saved list':'저장해 둔 목록'}</span>}
   {feed.value.sources&&Object.entries(feed.value.sources).filter(([,status])=>!status.ok).map(([name])=><span key={name} className={marketMetaClass}>{sourceLabel(name)} {en?'unreachable':'연결 안 됨'}</span>)}
   {feed.loading&&<LoaderCircle size={14} className="animate-spin"/>}
   <Button size="sm" variant="ghost" className="ml-auto" disabled={feed.loading} onClick={()=>setRefreshes(value=>value+1)} aria-label={en?'Refresh trends':'트렌드 새로고침'}>
    <RefreshCcw size={13}/>{en?'Refresh':'새로고침'}
   </Button>
   {items.length>6&&<Button size="sm" variant="ghost" onClick={()=>setExpanded(value=>!value)}>
    {expanded?(en?'Show less':'접기'):en?'Show all':'전체 보기'}
   </Button>}
  </div>
  {!feed.loading&&!items.length&&<p className="text-ui-tiny text-muted">{en?'Nothing to show right now.':'지금 보여줄 항목이 없습니다.'}</p>}
  {visible.length>0&&<DataTable className="text-ui-xs">
   <tbody className="divide-y divide-divider-soft">
    {visible.map(item=>{
     const state=installs[item.id]
     const installed=installedFrom(githubRepo(item.url))
     return <tr key={item.id}>
      <td className={cellClass+' w-24 pr-2.5 text-ui-tiny font-[650] whitespace-nowrap text-brand-hover'}>{item.catLabel}</td>
      <td className={cellClass+' min-w-0'}>
       <a href={item.url} target="_blank" rel="noopener noreferrer" className="block font-semibold [overflow-wrap:anywhere] text-ink-soft hover:text-brand-hover hover:underline">{item.title}</a>
       <small className="mt-px line-clamp-1 text-ui-tiny leading-normal text-muted">{item.summary}</small>
      </td>
      <td className={cellClass+' w-[170px] px-2.5 text-ui-tiny whitespace-nowrap text-muted max-[860px]:hidden'}>{sourceLabel(item.source)}{item.date?(' · '+item.date):''}</td>
      <td className={cellClass+' w-[150px] text-right whitespace-nowrap'}>
       {githubRepo(item.url)&&<Button size="sm" variant="ghost" disabled={state?.status==='running'} onClick={()=>void (installed?remove(item):install(item))}>
        {state?.status==='running'?<LoaderCircle size={12} className="animate-spin"/>:installed?<Trash2 size={12}/>:<Plus size={12}/>}
        {installed?(en?'Remove':'제거'):(en?'Add as skill':'스킬로 추가')}
       </Button>}
       {state&&state.status!=='running'&&<small role={state.status==='error'?'alert':'status'} className={'mt-0.5 block [overflow-wrap:anywhere] '+installStatusClass(state.status==='error')}>{state.message}</small>}
      </td>
     </tr>
    })}
   </tbody>
  </DataTable>}
 </section>
}
