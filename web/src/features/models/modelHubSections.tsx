import {Cloud,HardDrive,RefreshCw,Settings2,Sparkles} from 'lucide-react'
import {Button} from '../../components/Primitives'
import {t} from '../../i18n'
import {tx} from '../../i18n/uiExtra'
import type {Provider} from '../../api'
import type {CatalogProvider,FreeCatalog} from './providerPresets'

export type ProviderProbeState={list:string[];error?:string;info?:string;busy?:boolean}

export function Segmented<T extends string>({options,value,onChange,label}:{options:Array<{id:T;label:string}>;value:T;onChange:(id:T)=>void;label:string}){
 return <nav aria-label={label} className="flex shrink-0 flex-nowrap gap-1 overflow-x-auto rounded-xl border border-divider bg-surface p-1">
  {options.map(item=><Button variant="bare" key={item.id} type="button" aria-current={value===item.id?'page':undefined} onClick={()=>onChange(item.id)} className={'inline-flex min-h-9 shrink-0 items-center whitespace-nowrap rounded-lg px-3 py-1.5 text-ui-xs font-semibold transition-colors '+(value===item.id?'bg-brand-subtle text-brand-hover':'text-muted-strong hover:bg-surface-warm')}>{item.label}</Button>)}
 </nav>
}

export function FreeCatalogSections({freeCatalog,freeBusy,onRefresh}:{freeCatalog:FreeCatalog;freeBusy:boolean;onRefresh:()=>Promise<void>}){
 return <>
  <section className="mb-4 flex flex-wrap items-center gap-2 rounded-xl border border-divider bg-surface px-3 py-2 text-ui-tiny text-muted" title={t('models.freeCheck.note')}>
   <strong className="text-ink-soft">{t('models.freeCheck.title')}</strong>
   <span className="rounded bg-status-success-surface px-1.5 py-0.5 font-semibold text-status-success">{t('models.freeCheck.free',{count:freeCatalog.counts?.free||0})}</span>
   <span className="rounded bg-surface-warm px-1.5 py-0.5 font-semibold text-muted">{t('models.freeCheck.unknown',{count:freeCatalog.counts?.unknown||0})}</span>
   <span className="rounded bg-surface-hover px-1.5 py-0.5 font-semibold text-brand-warm">{t('models.freeCheck.paid',{count:freeCatalog.counts?.paid||0})}</span>
   {freeCatalog.providers.filter(p=>!p.reachable).length>0&&<span className="font-semibold text-status-danger">{t('models.freeCheck.failed',{count:freeCatalog.providers.filter(p=>!p.reachable).length})}</span>}
   <span className="ml-auto text-ui-micro text-muted">{freeCatalog.updatedAt?t('models.freeCheck.updated',{time:new Date(freeCatalog.updatedAt).toLocaleString()}):t('models.freeCheck.empty')}</span>
   <Button type="button" variant="ghost" size="sm" disabled={freeBusy} onClick={()=>void onRefresh()}>{freeBusy?<RefreshCw size={13} className="animate-spin"/>:<RefreshCw size={13}/>} {freeBusy?t('models.freeCheck.checking'):t('models.freeCheck.refresh')}</Button>
  </section>
  <section className="mb-4 rounded-2xl border border-divider bg-surface p-4">
   <h2 className="mb-2 text-ui-base font-semibold text-ink-soft">{tx('models.models.by.provider.ff821e')}</h2>
   <p className="mb-3 text-ui-xs text-muted">{tx('models.models.available.from.connected.providers.603144')}</p>
   {freeCatalog.providers.length===0?<p className="text-ui-xs text-muted">{tx('models.no.models.found.use.refresh.above.to.check.1f2e2b')}</p>:<div className="grid gap-2 sm:grid-cols-2">{freeCatalog.providers.map(provider=><div key={provider.providerId} className="rounded-xl border border-divider-soft bg-surface-soft p-3"><div className="flex items-center justify-between gap-2"><strong className="text-ui-xs text-ink-soft">{provider.providerName}</strong><span className={'text-ui-micro '+(provider.reachable?'text-status-success':'text-status-danger')}>{provider.reachable?tx('models.connected.ca3372'):tx('models.not.connected.yet.247c1e')}</span></div><details className="mt-2"><summary className="cursor-pointer text-ui-micro text-muted">{tx('models.model.list.08828a')}</summary><div className="mt-2 max-h-40 space-y-1 overflow-auto">{provider.models.filter(model=>model.free===true).map(model=><p key={model.id} className="break-all text-ui-tiny text-muted-strong">{model.id}</p>)}{!provider.models.some(model=>model.free===true)&&<p className="text-ui-tiny text-muted">{tx('models.no.models.to.show.fc7bcc')}</p>}</div></details></div>)}</div>}
  </section>
 </>
}

export function BrowseCatalogSection({loading,visible,limit,onReload,onMore,onViewModels}:{loading:boolean;visible:CatalogProvider[];limit:number;onReload:()=>Promise<unknown>;onMore:()=>void;onViewModels:(id:string)=>void}){
 return <section className="rounded-2xl border border-divider bg-surface p-5 shadow-quiet">
   <div className="mb-3 flex flex-wrap items-start justify-between gap-2"><div><h2 className="m-0 text-ui-lg font-bold text-ink">{t('models.catalog.title')}</h2><p className="mt-1 text-ui-xs text-muted">{t('models.catalog.desc')}</p></div><Button type="button" variant="ghost" size="sm" disabled={loading} onClick={()=>void onReload()}>{loading?<RefreshCw size={13} className="animate-spin"/>:<RefreshCw size={13}/>} {t('models.catalog.refresh')}</Button></div>
   {!loading&&visible.length===0&&<p className="py-4 text-center text-ui-tiny text-muted">{tx('models.no.providers.to.show.right.now.e30797')}</p>}
   {loading&&<p className="py-4 text-center text-ui-tiny text-muted">{t('models.catalog.loading')}</p>}
   <div className="grid max-h-[420px] grid-cols-1 gap-2 overflow-auto sm:grid-cols-2 xl:grid-cols-3">{visible.slice(0,limit).map(p=><div key={p.id} className="flex min-w-0 items-center justify-between gap-2 rounded-xl border border-divider-soft bg-surface-soft px-3 py-2.5"><div className="min-w-0"><strong className="block truncate text-ui-xs text-ink-soft">{p.name}</strong><small className="block truncate text-ui-micro text-muted">{t('models.catalog.modelCount',{count:p.models})}</small></div><Button type="button" size="sm" variant="secondary" onClick={()=>onViewModels(p.id)}>{tx('models.view.models.392b9c')}</Button></div>)}</div>
   {visible.length>limit&&<div className="mt-3 text-center"><Button type="button" variant="secondary" onClick={()=>onMore()}>{tx('models.show.more.providers.v0.remaining.268bc1',{v0:visible.length-limit})}</Button></div>}
  </section>
}

export function RegisteredProviders({providers,counts,savedId,onProbe,onSettings}:{providers:Provider[];counts:Record<string,ProviderProbeState>;savedId:string;onProbe:(provider:Provider)=>Promise<void>;onSettings:(provider:Provider)=>void}){
 if(!providers.length)return null
 return <div className="mb-4 rounded-xl border border-divider-soft bg-surface-soft p-3"><h3 className="m-0 text-ui-xs font-semibold text-ink-soft">{t('models.registeredList',{count:providers.length})}</h3><div className="mt-2 max-h-[320px] divide-y divide-divider-soft overflow-auto">{providers.map(p=><div key={p.id} className="flex flex-wrap items-center gap-3 py-2.5"><span className="grid size-8 shrink-0 place-items-center rounded-lg bg-surface-warm text-brand">{p.local?<HardDrive size={15}/>:p.kind==='codex'?<Sparkles size={15}/>:<Cloud size={15}/>}</span><div className="min-w-0 flex-1"><div className="text-ui-xs font-semibold text-ink-soft">{p.name}{p.kind==='codex'&&<span className="ml-2 rounded bg-surface-warm px-1.5 py-0.5 text-ui-micro font-bold text-ink-muted">{tx('models.account.login.66c1c5')}</span>}{(p.reflection ?? p.learning)&&<span className="ml-2 rounded bg-brand-subtle px-1.5 py-0.5 text-ui-micro font-bold text-brand-hover">{t('models.review')}</span>}{p.kind!=='cli'&&(!p.local||p.integration==='freellmapi')&&p.hasKey===false&&<span className="ml-2 rounded bg-divider-quiet px-1.5 py-0.5 text-ui-micro text-muted">{t('models.needKey')}</span>}{p.capabilities?.vision===true&&<span className="ml-2 rounded bg-divider-soft px-1.5 py-0.5 text-ui-micro font-bold text-status-success">{t('models.visionBadge')}</span>}{!p.enabled&&<span className="ml-2 text-ui-micro text-muted">{t('models.disabled')}</span>}</div><details className="mt-0.5"><summary className="cursor-pointer text-ui-micro text-muted">{tx('models.details.744c6c')}</summary><div className="mt-0.5 break-all text-ui-tiny text-muted">{p.baseUrl}</div>{p.model&&<div className="mt-0.5 text-ui-micro text-muted">{t('models.defaultModel')} · {p.model}</div>}{p.requestsPerMinute?<div className="mt-0.5 text-ui-micro text-muted">{t('models.perMinute',{count:p.requestsPerMinute})}</div>:null}</details>{counts[p.id]?.error&&<div className="mt-1 text-ui-tiny text-status-danger">{counts[p.id].error}</div>}{counts[p.id]?.info&&<div className="mt-1 text-ui-tiny text-muted">{counts[p.id].info}</div>}{counts[p.id]&&!counts[p.id].busy&&!counts[p.id].error&&!counts[p.id].list.length&&<div className="mt-1 text-ui-tiny text-muted">{t('models.emptyList')}</div>}{(counts[p.id]?.list.length??0)>0&&<div className="mt-1 text-ui-micro text-status-success">{t('models.recognized',{count:counts[p.id].list.length})} · {counts[p.id].list.slice(0,2).join(', ')}</div>}</div><Button className="rounded-md px-2 py-1 text-ui-tiny text-brand hover:bg-status-danger-surface" type="button" disabled={counts[p.id]?.busy} onClick={()=>void onProbe(p)}>{counts[p.id]?.busy?t('models.checking'):t('models.checkModels')}</Button>{savedId===p.id&&<span role="status" className="text-ui-tiny text-status-success">{t('models.saved')}</span>}{p.enabled!==false&&<a className="text-ui-tiny font-semibold text-brand hover:underline" href={'#/chat?provider='+encodeURIComponent(p.id)}>{t('models.chatSelect')}</a>}<Button className="rounded-md p-2 text-muted hover:bg-surface-warm" type="button" onClick={()=>onSettings(p)} aria-label={t('models.dlg.settingsAria',{name:p.name})}><Settings2 size={15}/></Button></div>)}</div></div>
}
