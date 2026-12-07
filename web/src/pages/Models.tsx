import {piWebEnabled} from '../pi-web'
import {PiProviderAuth} from '../features/PiProviderAuth'
import {PiNativeLocalModels} from '../features/PiNativeLocalModels'
import {WindowsModelLibrary} from '../features/WindowsModelLibrary'
import {PiNativeProviderCatalog} from '../features/PiNativeProviderCatalog'
import {PiNativeFreeModels} from '../features/PiNativeFreeModels'
import { Cloud,HardDrive,Plus,Search,Settings2,Sparkles } from 'lucide-react'
import { DominionCloudAccount } from '../components/DominionCloudAccount'
import { ModelExplorer } from '../components/ModelExplorer'
import { Button,TextInput } from '../components/Primitives'
import { Notice } from '../components/UI'
import { FreeModelsPanel } from '../features/models/FreeModelsPanel'
import { ModelAccountsPanel } from '../features/models/ModelAccountsPanel'
import { ProviderCatalogPanel } from '../features/models/ProviderCatalogPanel'
import { ProviderConnectionDialog } from '../features/models/ProviderConnectionDialog'
import { ProviderPresetGrid } from '../features/models/ProviderPresetGrid'
import { t } from '../i18n'

import { type ProviderPreset } from '../features/models/catalog'
import { useModelHub } from '../hooks/useModelHub'

export function ModelHub(){
 const hub=useModelHub()
 const { providers, cli, counts, error, savedId, removedName, integration, providerList, modal, tab, setTab, category, setCategory, query, setQuery, localExplorerView, browseProviderId, setBrowseProviderId, freeCatalog, name, baseUrl, kind, local, reflection, probe, open, openPreset, visiblePresets, visibleProviders, tabs }=hub
 return <div className="mx-auto w-full max-w-[1200px] px-4 pt-2 pb-5 sm:px-6 lg:pt-3">

  <div className="mb-3 flex flex-wrap items-center gap-2">
   <div className="flex flex-wrap gap-1 rounded-xl border border-divider bg-surface p-1">
    {tabs.map(item=><Button variant="bare" key={item.id} type="button" onClick={()=>{setTab(item.id);setCategory('all');if(item.id==='connect')setBrowseProviderId('')}} className={'inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-[12px] font-semibold transition-colors '+(tab===item.id?'bg-brand text-white':'text-ink-secondary hover:bg-surface-hover')}>{item.label}{item.count!==undefined&&<span className={'rounded px-1.5 py-0.5 text-[10px] '+(tab===item.id?'bg-white/20':'bg-[#F0EAE0] text-ink-soft')}>{item.count}</span>}</Button>)}
   </div>
   {<Button type="button" onClick={()=>{open();if(tab==='local')hub.setLocal(true)}} className="ml-auto inline-flex h-8 items-center gap-2 rounded-lg border border-border-field bg-white px-3 text-[11px] font-semibold text-ink-strong hover:bg-surface-soft"><Plus size={14}/> {t('models.apiAdd')}</Button>}
   {tab==='providers'&&<><div className="relative min-w-[180px] flex-1 sm:max-w-[280px]"><Search size={14} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-ink-placeholder"/><TextInput value={query} onChange={e=>setQuery(e.target.value)} placeholder={t('models.providerSearch')} className="!pl-8 !text-[12px]"/></div>
    {tab==='providers'&&<div className="flex flex-wrap gap-1">{(['all','free','cloud'] as const).map(value=><Button variant="bare" key={value} type="button" onClick={()=>setCategory(value)} className={'rounded-lg border px-2.5 py-1.5 text-[11px] font-semibold '+(category===value?'border-brand bg-brand-soft text-brand-hover':'border-divider bg-white text-muted')}>{t(value==='all'?'models.filter.all':value==='free'?'models.filter.free':'models.filter.cloud')}</Button>)}</div>}</>}
  </div>

  {piWebEnabled&&['providers','oauth','connect'].includes(tab)&&<PiProviderAuth/>}
  {piWebEnabled?tab==='free'?<PiNativeFreeModels/>:null:<FreeModelsPanel hub={hub}/>}
  
  {(tab==='cloud'||!piWebEnabled&&tab==='connect')&&<div className="mb-4"><DominionCloudAccount key={tab} initialTab={tab==='connect'?'providers':'cloud'} initialProviderId={tab==='connect'?browseProviderId:undefined} hideManagementNavigation onProviderAdded={providers.reload}/></div>}
   {piWebEnabled?tab==='catalog'?<PiNativeProviderCatalog onAuthenticate={()=>setTab('oauth')}/>:null:<ProviderCatalogPanel hub={hub}/>}

  {!piWebEnabled&&<ModelAccountsPanel hub={hub}/>}

  {tab==='local'&&<div className="mb-4">{piWebEnabled?<><WindowsModelLibrary/><PiNativeLocalModels key={savedId+'|'+removedName}/></>:<ModelExplorer initialView={localExplorerView} key={localExplorerView}/>}</div>}
  {(tab==='providers'||tab==='local')&&<section className="rounded-2xl border border-divider bg-surface p-4 shadow-[0_1px_2px_rgba(36,33,29,.04)]">
   <details open>
    <summary className="cursor-pointer text-[12px] font-semibold text-ink-strong">{tab==='local'?'로컬 서버 연결 · Ollama / LM Studio / llama.cpp / vLLM': 'API 연결 추가·관리'}</summary>
    <div className="mt-3">
   {tab==='providers'&&<div className="mb-4 flex flex-wrap items-center justify-between gap-3"><h2 className="m-0 text-[14px] font-semibold text-ink-strong">등록된 API 연결</h2><span className="text-[11px] text-muted">{visibleProviders.length}개 연결</span></div>}

   {visibleProviders.length>0&&<details ref={providerList} className="mb-4 rounded-xl border border-divider-soft bg-surface-soft p-3" open><summary className="cursor-pointer text-[12px] font-semibold text-ink-strong">{t('models.registeredList',{count:visibleProviders.length})}</summary><div className="mt-2 max-h-[320px] divide-y divide-divider-soft overflow-auto">{visibleProviders.map(p=><div key={p.id} className="flex flex-wrap items-center gap-3 py-2.5"><span className="grid size-8 shrink-0 place-items-center rounded-lg bg-surface-hover text-brand">{p.local?<HardDrive size={15}/>:p.kind==='codex'?<Sparkles size={15}/>:<Cloud size={15}/>}</span><div className="min-w-0 flex-1"><div className="text-[12px] font-semibold text-ink-strong">{p.name}{p.kind==='codex'&&<span className="ml-2 rounded bg-[#E9E1F5] px-1.5 py-0.5 text-[9px] font-bold text-[#6B4FA0]">OAuth</span>}{(p.reflection ?? p.learning)&&<span className="ml-2 rounded bg-[#FBE7D8] px-1.5 py-0.5 text-[9px] font-bold text-brand-hover">{t('models.review')}</span>}{p.kind!=='cli'&&(!p.local||p.integration==='freellmapi')&&p.hasKey===false&&<span className="ml-2 rounded bg-[#EDE8DE] px-1.5 py-0.5 text-[9px] text-ink-soft">{t('models.needKey')}</span>}{!p.enabled&&<span className="ml-2 text-[10px] text-ink-placeholder">{t('models.disabled')}</span>}</div><div className="mt-0.5 break-all text-[11px] text-ink-soft">{p.baseUrl}</div>{p.model&&<div className="mt-0.5 text-[10px] text-ink-subtle">{t('models.defaultModel')} · {p.model}</div>}{p.requestsPerMinute?<div className="mt-0.5 text-[10px] text-ink-subtle">{t('models.perMinute',{count:p.requestsPerMinute})}</div>:null}{counts[p.id]?.error&&<div className="mt-1 text-[11px] text-rose-600">{counts[p.id].error}</div>}{counts[p.id]?.info&&<div className="mt-1 text-[11px] text-muted">{counts[p.id].info}</div>}{counts[p.id]&&!counts[p.id].busy&&!counts[p.id].error&&!counts[p.id].list.length&&<div className="mt-1 text-[11px] text-ink-soft">{t('models.emptyList')}</div>}{(counts[p.id]?.list.length??0)>0&&<div className="mt-1 text-[10px] text-emerald-700">{t('models.recognized',{count:counts[p.id].list.length})} · {counts[p.id].list.slice(0,2).join(', ')}</div>}</div><Button className="rounded-md px-2 py-1 text-[11px] text-brand hover:bg-brand-soft" type="button" disabled={counts[p.id]?.busy} onClick={()=>void probe(p)}>{counts[p.id]?.busy?t('models.checking'):t('models.checkModels')}</Button>{savedId===p.id&&<span role="status" className="text-[11px] text-emerald-700">{t('models.saved')}</span>}{p.enabled!==false&&<a className="text-[11px] font-semibold text-brand hover:underline" href={'#/chat?provider='+encodeURIComponent(p.id)}>{t('models.chatSelect')}</a>}<Button className="rounded-md p-2 text-ink-soft hover:bg-surface-hover" type="button" onClick={()=>p.kind==='cli'||piWebEnabled&&!p.piCustom?setTab('oauth'):open(p)} aria-label={t('models.dlg.settingsAria',{name:p.name})}><Settings2 size={15}/></Button></div>)}</div></details>}

   <div className="mb-2 text-[11px] text-ink-soft">{tab==='local'?'로컬 실행기 연결':'연결 가능한 업체'} · {visiblePresets.length}개</div>
   <ProviderPresetGrid presets={visiblePresets} providers={providers.value} onOpen={open} onRegister={preset=>openPreset(preset as ProviderPreset)} showEndpoint/>
    </div>
   </details>
  </section>}
  {tab==='huggingface'&&<div className="mt-2">{piWebEnabled?<WindowsModelLibrary view="search"/>:<ModelExplorer key="huggingface-browser" initialView="search" hideNavigation/>}</div>}

  {removedName&&<p role="status" className="mb-4 mt-4 text-[12px] text-emerald-700">{t('models.dlg.disconnected',{name:removedName})}</p>}
  {!modal&&<div className="mt-4"><Notice message={error||providers.error||(tab==='free'?freeCatalog.error:tab==='oauth'?cli.error:'')}/></div>}
  <ProviderConnectionDialog hub={hub}/>
 </div>
}
