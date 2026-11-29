// Shared presentation only; accepts server-derived catalog records and callbacks.
import {useEffect,useState} from 'react'
import {BadgeCheck,Blocks,Flame,LoaderCircle,Star} from 'lucide-react'
import {Button} from '../../../components/Primitives'
import {loadArtwork} from './artwork'
import {registryCategoryIcon} from '../../../vendor/openclaw/RegistryCategoryIcon'
import type {Category,Plugin} from './usePluginDirectory'
import type {Installation} from './usePluginInstall'

export function PluginFilters({categories,selected,onSelect,en}:{categories:Category[];selected:string;onSelect:(id:string)=>void;en:boolean}){
 return <nav aria-label={en?'Plugin categories':'플러그인 분야'} className="plugin-category-filters">{[{slug:'all',label:en?'All':'전체',icon:<Blocks size={20}/>},{slug:'featured',label:en?'Featured':'추천',icon:<Star size={20}/>},{slug:'popular',label:en?'Popular':'인기',icon:<Flame size={20}/>}].map(item=><button type="button" key={item.slug} aria-pressed={selected===item.slug} onClick={()=>onSelect(item.slug)}>{item.icon}{item.label}</button>)}{categories.map(category=><button type="button" key={category.slug} title={category.description} aria-pressed={selected===category.slug} onClick={()=>onSelect(category.slug)}>{registryCategoryIcon(category.icon)}{category.label}</button>)}</nav>
}

function artwork(value?:string|null){if(!value)return undefined;try{const url=new URL(value,'https://clawhub.ai');return url.protocol==='https:'?'/api/plugins/artwork?src='+encodeURIComponent(url.href):undefined}catch{return undefined}}

export function PluginArtwork({item,large=false}:{item:Plugin;large?:boolean}){
 const sources=[...new Set([artwork(item.icon),artwork(item.ownerImage)].filter(Boolean))] as string[]
 const [index,setIndex]=useState(0),[data,setData]=useState<string>()
 const source=sources[index]
 useEffect(()=>setIndex(0),[item.icon,item.ownerImage])
 useEffect(()=>{let live=true;setData(undefined);if(source)void loadArtwork(source).then(value=>{if(live)setData(value)}).catch(()=>{if(live)setIndex(value=>value+1)});return()=>{live=false}},[source])
 return <span className={'plugin-catalog-card__art '+(large?'plugin-artwork-large':'')}>{data?<img src={data} alt="" loading="lazy" onError={()=>setIndex(value=>value+1)} className="h-full w-full object-contain"/>:<span className="plugin-artwork-fallback">{(item.displayName||item.name).slice(0,2).toUpperCase()}</span>}</span>
}

export function PluginCard({item,en,onOpen,onInstall,operation,onProgress}:{item:Plugin;en:boolean;onOpen:()=>void;onInstall:()=>void;operation?:Installation;onProgress:()=>void}){
 return <article className="plugin-catalog-card"><button type="button" className="plugin-catalog-card__primary-link" aria-label={(en?'Details: ':'상세 보기: ')+(item.displayName||item.name)} onClick={onOpen}/><div className="plugin-catalog-card__content"><div className="installed-plugins-card__head"><PluginArtwork item={item}/><div className="installed-plugins-card__identity"><div className="plugin-card-title-row"><h3>{item.displayName||item.name}</h3>{item.ownerOfficial&&<BadgeCheck className="size-4 shrink-0 text-blue-600" aria-label={en?'Verified publisher':'확인된 게시자'}/>}</div><span className="plugin-card-author">{item.ownerHandle?'@'+item.ownerHandle:item.host?.packageName||item.latestVersion||''}</span></div><div className="plugin-catalog-card__action">{item.installed?<span className={'plugin-state-dot '+(item.host?.state==='needs-setup'?'needs-setup':item.host?.state==='error'?'has-error':item.enabled?'is-enabled':'')} role="img" aria-label={item.host?.state==='needs-setup'?(en?'Setup required':'추가 설정 필요'):item.host?.state==='error'?(en?'Needs attention':'확인 필요'):item.enabled?(en?'Enabled':'활성화됨'):(en?'Disabled':'비활성화됨')}/>:<InstallButton en={en} operation={operation} onInstall={onInstall} onProgress={onProgress}/>}</div></div><p className="installed-plugins-card__summary">{item.summary}</p></div></article>
}

export function InstallButton({en,operation,onInstall,onProgress}:{en:boolean;operation?:Installation;onInstall:()=>void;onProgress:()=>void}){
 return <Button variant="secondary" className="plugin-catalog-card__install" aria-busy={operation?.status==='running'} onClick={operation&&operation.status!=='completed'?onProgress:onInstall}>{operation?.status==='running'?<LoaderCircle size={15} className="animate-spin"/>:null}{operation?.status==='running'?(en?'Installing':'설치 중'):operation?.status==='failed'?(en?'Check status':'상태 확인'):(en?'Install':'설치')}</Button>
}
