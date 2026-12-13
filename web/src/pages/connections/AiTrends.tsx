// The curated Korean AI trend feed. The backend proxies dominionai.kr so CORS
// never blocks the tab, and every repository item can be added as a skill.
import {useMemo,useState} from 'react'
import {
 ArrowUpRight,Check,ExternalLink,Flame,LoaderCircle,Plus,RefreshCcw,Sparkles,Tag,
} from 'lucide-react'
import {post} from '../../api'
import {Button,TextInput} from '../../components/Primitives'
import {Notice,Panel,useRemote} from '../../components/UI'
import {useLocale} from '../../i18n'

type Item={
 id:string;cat:string;catLabel:string;date:string;title:string;summary:string;
 meta?:string;stars?:number|null;url:string;urlLabel?:string;source?:string;
}
type Feed={
 site?:string;title?:string;generatedAt?:string;checkedWindow?:string;disclaimer?:string;
 fetchedAt?:string;stale?:boolean;
 sources?:{name:string;url:string;note?:string}[];
 items?:Item[];
}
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
function when(value?:string){
 if(!value)return ''
 const date=new Date(value)
 if(Number.isNaN(date.getTime()))return value
 return date.toLocaleString('ko-KR',{month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit'})
}

export function AiTrends(){
 const english=useLocale()==='en'
 const feed=useRemote<Feed>('/api/market/ai-trends',{items:[]},false)
 const [category,setCategory]=useState('all')
 const [query,setQuery]=useState('')
 const [installs,setInstalls]=useState<Record<string,Install>>({})
 const items=feed.value.items||[]
 const categories=useMemo(()=>{
  const seen=new Map<string,string>()
  for(const item of items)if(item.cat&&item.catLabel&&!seen.has(item.cat))seen.set(item.cat,item.catLabel)
  return [...seen.entries()]
 },[items])
 const visible=useMemo(()=>items.filter(item=>
  (category==='all'||item.cat===category)
  &&(!query.trim()||(item.title+' '+item.summary+' '+(item.meta||'')).toLowerCase().includes(query.trim().toLowerCase()))),
 [items,category,query])

 const install=async(item:Item)=>{
  const repo=githubRepo(item.url)
  if(!repo)return
  setInstalls(current=>({...current,[item.id]:{status:'running',message:english?'Cloning and importing skills…':'저장소를 받아 스킬을 가져오는 중…'}}))
  try{
   const result=await post<{installed?:{name?:string}[]}>('/api/market/install',{repo})
   const names=(result.installed||[]).map(skill=>skill.name).filter(Boolean)
   setInstalls(current=>({...current,[item.id]:{status:'done',message:names.length?(english?'Added: ':'추가됨: ')+names.join(', '):(english?'Installed':'설치 완료')}}))
  }catch(e){
   setInstalls(current=>({...current,[item.id]:{status:'error',message:(e as Error).message}}))
  }
 }

 return <div className="grid gap-4">
  <div className="flex flex-wrap items-start justify-between gap-3">
   <div className="min-w-0">
    <h2 className="m-0 flex items-center gap-2 text-ui-heading font-bold tracking-tight text-ink"><Sparkles size={19} className="text-brand"/>{english?'AI trends':'AI 트렌드'}</h2>
    <p className="mt-2 max-w-2xl text-ui-sm leading-6 text-muted">{english?'Curated Korean summaries of new models, open weights and fast-rising GitHub projects. The feed is proxied from dominionai.kr and cached, so the tab keeps working when the origin is slow.':'신모델·오픈웨이트·GitHub 급상승 항목을 한국어로 정리한 피드입니다. dominionai.kr에서 백엔드로 받아 캐시하므로 원본이 느려도 탭이 멈추지 않습니다. GitHub 저장소 항목은 SKILL.md 스킬 묶음이 있으면 바로 추가합니다.'}</p>
   </div>
   <Button variant="secondary" size="sm" disabled={feed.loading} onClick={()=>void feed.reload()}>
    {feed.loading?<LoaderCircle size={14} className="animate-spin"/>:<RefreshCcw size={14}/>}{english?'Refresh':'새로고침'}
   </Button>
  </div>
  <div className="flex flex-wrap items-center gap-2 text-ui-tiny text-muted">
   {feed.value.checkedWindow&&<span className="rounded-md bg-surface-soft px-2 py-1">{feed.value.checkedWindow}</span>}
   {feed.value.generatedAt&&<span>{english?'Published':'갱신'} {when(feed.value.generatedAt)}</span>}
   {feed.value.stale&&<span role="status" className="rounded-md bg-amber-50 px-2 py-1 font-semibold text-amber-800">{english?'Cached copy':'캐시된 사본'}</span>}
  </div>
  <Notice message={feed.error} onRetry={()=>void feed.reload()} retrying={feed.loading}/>
  {items.length>0&&<div className="flex flex-wrap items-center gap-1.5">
   <Button size="sm" variant={category==='all'?'primary':'ghost'} onClick={()=>setCategory('all')}>{english?'All':'전체'}</Button>
   {categories.map(([id,label])=><Button key={id} size="sm" variant={category===id?'primary':'ghost'} onClick={()=>setCategory(id)}>{label}</Button>)}
   <span className="mx-1 h-5 border-l border-divider"/>
   <div className="min-w-0 flex-1 sm:max-w-xs"><TextInput aria-label={english?'Search trends':'AI 트렌드 검색'} value={query} onChange={e=>setQuery(e.target.value)} placeholder={english?'Search title, summary, tag':'제목·요약·태그 검색'} className="!py-1.5"/></div>
  </div>}
  {feed.loading&&!items.length&&<p role="status" className="flex items-center gap-2 p-6 text-ui-sm text-muted"><LoaderCircle size={16} className="animate-spin"/>{english?'Loading the feed…':'피드를 불러오는 중…'}</p>}
  <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
   {visible.map(item=>{
    const repo=githubRepo(item.url)
    const state=installs[item.id]
    return <Panel key={item.id} className="flex min-w-0 flex-col gap-3 rounded-2xl p-4">
     <div className="flex flex-wrap items-center gap-1.5 text-ui-micro">
      <span className="rounded-md bg-brand-subtle px-2 py-0.5 font-semibold text-brand-hover">{item.catLabel}</span>
      <span className="text-muted">{item.date}</span>
      {typeof item.stars==='number'&&<span className="inline-flex items-center gap-1 text-muted"><Flame size={12}/>{item.stars.toLocaleString('ko-KR')}</span>}
     </div>
     <div className="min-w-0">
      <h3 className="m-0 break-words text-ui-body font-bold text-ink">{item.title}</h3>
      <p className="mt-1.5 line-clamp-4 text-ui-xs leading-5 text-muted-strong">{item.summary}</p>
     </div>
     {item.meta&&<p className="flex items-start gap-1.5 text-ui-micro leading-5 text-muted"><Tag size={12} className="mt-0.5 shrink-0"/><span className="min-w-0 break-words">{item.meta}</span></p>}
     <div className="mt-auto grid gap-2 border-t border-divider-soft pt-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
       {repo?<Button size="sm" variant="secondary" disabled={state?.status==='running'||state?.status==='done'} onClick={()=>void install(item)}>
        {state?.status==='running'?<LoaderCircle size={13} className="animate-spin"/>:state?.status==='done'?<Check size={13}/>:<Plus size={13}/>}
        {state?.status==='running'?(english?'Adding':'추가 중'):state?.status==='done'?(english?'Added':'추가됨'):(english?'Add as skill':'스킬로 추가')}
       </Button>:<span className="text-ui-micro text-muted">{item.urlLabel||item.source}</span>}
       <a href={item.url} target="_blank" rel="noopener noreferrer" className="inline-flex items-center gap-1 text-ui-micro font-semibold text-brand-hover hover:underline">
        {english?'Open source':'원문'}<ExternalLink size={12}/>
       </a>
      </div>
      {state&&state.status!=='running'&&<p role={state.status==='error'?'alert':'status'} className={'break-words rounded-lg px-2 py-1.5 text-ui-micro leading-5 '+(state.status==='error'?'bg-rose-50 text-rose-700':'bg-emerald-50 text-emerald-700')}>{state.message}</p>}
      <details className="text-ui-micro text-muted">
       <summary className="cursor-pointer select-none font-semibold">{english?'Source details':'출처 정보'}</summary>
       <div className="mt-1.5 grid gap-1 rounded-lg bg-surface-soft p-2">
        <span className="break-all">{item.url}</span>
        {item.source&&<span>{item.source}{item.urlLabel?' · '+item.urlLabel:''}</span>}
        <a href={item.url} target="_blank" rel="noopener noreferrer" className="inline-flex items-center gap-1 font-semibold text-brand-hover">{english?'Open':'열기'}<ArrowUpRight size={11}/></a>
       </div>
      </details>
     </div>
    </Panel>
   })}
  </div>
  {!feed.loading&&items.length>0&&!visible.length&&<Panel className="p-6 text-center text-ui-sm text-muted">{english?'No trend matches this filter.':'이 필터에 맞는 항목이 없습니다.'}</Panel>}
  {(feed.value.sources||[]).length>0&&<details className="rounded-xl border border-divider bg-surface-soft p-3 text-ui-xs text-muted">
   <summary className="cursor-pointer font-semibold text-ink-soft">{english?'Feed sources':'피드 출처'} · {(feed.value.sources||[]).length}</summary>
   <ul className="mt-2 grid gap-1.5">
    {(feed.value.sources||[]).map(source=><li key={source.url} className="break-words">
     <a href={source.url} target="_blank" rel="noopener noreferrer" className="font-semibold text-brand-hover hover:underline">{source.name}</a>
     {source.note&&<span> — {source.note}</span>}
    </li>)}
   </ul>
   {feed.value.disclaimer&&<p className="mt-2 leading-5">{feed.value.disclaimer}</p>}
  </details>}
 </div>
}
