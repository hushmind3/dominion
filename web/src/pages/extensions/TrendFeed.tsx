// The curated Korean AI trend feed from dominionai.kr, read through the engine's
// cached proxy. Rows stay compact so the marketplace grid above keeps the room;
// a repository item can still be added as a skill from its row.
import {useMemo,useState} from 'react'
import {Check,ExternalLink,LoaderCircle,Plus,RefreshCcw,Sparkles} from 'lucide-react'
import {post} from '../../api'
import {Button,DataTable} from '../../components/Primitives'
import {installStatusClass,marketLabelClass,marketLinkClass,marketMetaClass} from './catalog/uiClasses'
import {useRemote} from '../../components/UI'
import {useLocale} from '../../i18n'

type Item={id:string;cat:string;catLabel:string;date:string;title:string;summary:string;meta?:string;stars?:number|null;url:string;urlLabel?:string;source?:string}
type Feed={generatedAt?:string;checkedWindow?:string;stale?:boolean;items?:Item[]}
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
 const feed=useRemote<Feed>('/api/market/ai-trends',{items:[]},false)
 const [expanded,setExpanded]=useState(false)
 const [installs,setInstalls]=useState<Record<string,Install>>({})
 const items=[...(feed.value.items||[])].sort((a,b)=>(b.stars||0)-(a.stars||0))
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
 return <section aria-label={en?'AI trends':'AI 트렌드'} className="mt-6 border-t border-divider pt-3.5">
  <div className="mb-2 flex flex-wrap items-center gap-2">
   <span className={marketLabelClass}><Sparkles size={15}/>{en?'AI trends':'AI 트렌드'} · dominionai.kr</span>
   {feed.value.generatedAt&&<span className={marketMetaClass}>{en?'updated':'갱신'} {feed.value.generatedAt.slice(5,16).replace('T',' ')}</span>}
   {feed.value.stale&&<span className={marketMetaClass}>{en?'cached copy':'캐시된 사본'}</span>}
   {feed.loading&&<LoaderCircle size={14} className="animate-spin"/>}
   <Button size="sm" variant="ghost" className="ml-auto" disabled={feed.loading} onClick={()=>void feed.reload()} aria-label={en?'Refresh trends':'트렌드 새로고침'}>
    <RefreshCcw size={13}/>{en?'Refresh':'새로고침'}
   </Button>
   {items.length>6&&<Button size="sm" variant="ghost" onClick={()=>setExpanded(value=>!value)}>
    {expanded?(en?'Show less':'접기'):(en?'Show all':'전체 ')+items.length}
   </Button>}
  </div>
  {feed.error&&!items.length&&<p className="text-ui-tiny text-muted">{en?'Not connected: the trend list could not be loaded. Check the connection and refresh.':'연결 안 됨: 트렌드 목록을 불러오지 못했습니다. 연결을 확인하고 새로고침하세요.'}</p>}
  {visible.length>0&&<DataTable className="text-ui-xs">
   <tbody className="divide-y divide-divider-soft">
    {visible.map(item=>{
     const repo=githubRepo(item.url)
     const state=installs[item.id]
     return <tr key={item.id}>
      <td className={cellClass+' w-24 pr-2.5 text-ui-tiny font-[650] whitespace-nowrap text-brand-hover'}>{item.catLabel}</td>
      <td className={cellClass+' min-w-0'}>
       <a href={item.url} target="_blank" rel="noopener noreferrer" className="block font-semibold [overflow-wrap:anywhere] text-ink-soft hover:text-brand-hover hover:underline">{item.title}</a>
       <small className="mt-px line-clamp-1 text-ui-tiny leading-normal text-muted">{item.summary}</small>
      </td>
      <td className={cellClass+' w-[110px] px-2.5 text-ui-tiny whitespace-nowrap text-muted max-[860px]:hidden'}>{item.stars?('★ '+item.stars.toLocaleString()+' · '):''}{item.date}</td>
      <td className={cellClass+' w-[150px] text-right whitespace-nowrap'}>
       {repo?<Button size="sm" variant="ghost" disabled={state?.status==='running'||state?.status==='done'} onClick={()=>void install(item)}>
        {state?.status==='running'?<LoaderCircle size={12} className="animate-spin"/>:state?.status==='done'?<Check size={12}/>:<Plus size={12}/>}
        {state?.status==='done'?(en?'Added':'추가됨'):(en?'Add as skill':'스킬로 추가')}
       </Button>:<a href={item.url} target="_blank" rel="noopener noreferrer" className={marketLinkClass}>{item.urlLabel||item.source||'원문'}<ExternalLink size={11}/></a>}
       {state&&state.status!=='running'&&<small role={state.status==='error'?'alert':'status'} className={'mt-0.5 block [overflow-wrap:anywhere] '+installStatusClass(state.status==='error')}>{state.message}</small>}
      </td>
     </tr>
    })}
   </tbody>
  </DataTable>}
 </section>
}
