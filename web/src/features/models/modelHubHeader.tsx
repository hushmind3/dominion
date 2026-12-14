import {Plus,Search} from 'lucide-react'
import {type Provider} from '../../api'
import {Button,TextInput} from '../../components/Primitives'
import {t,useLocale} from '../../i18n'
import {tx} from '../../i18n/uiExtra'
import {ProviderPresetGrid,type PresetGridItem} from './ProviderPresetGrid'
import {RegisteredProviders,Segmented} from './modelHubSections'
import {type AccountView,type CatalogView,type PresetCategory,type ProviderPreset,type Tab} from './providerPresets'

export function ModelHubHeader({tabs,tab,catalogView,accountView,query,category,onTab,onCatalogView,onAccountView,onAdd,onQuery,onCategory}:{tabs:Array<{id:Tab;label:string;count?:number}>;tab:Tab;catalogView:CatalogView;accountView:AccountView;query:string;category:'all'|PresetCategory;onTab:(tab:Tab)=>void;onCatalogView:(view:CatalogView)=>void;onAccountView:(view:AccountView)=>void;onAdd:()=>void;onQuery:(value:string)=>void;onCategory:(value:'all'|PresetCategory)=>void}){
 useLocale()
 return <>
  <div className="mb-3 flex flex-nowrap items-center gap-2 overflow-x-auto pb-1">
   <nav aria-label={tx('models.model.management.01baf3')} className="flex max-w-full flex-nowrap gap-1 overflow-x-auto rounded-xl border border-divider bg-surface p-1">
    {tabs.map(item=><Button variant="bare" key={item.id} type="button" aria-current={tab===item.id?'page':undefined} onClick={()=>onTab(item.id)} className={'inline-flex min-h-9 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-lg px-3 py-1.5 text-ui-xs font-semibold transition-colors '+(tab===item.id?'bg-brand text-white':'text-muted-strong hover:bg-surface-warm')}>{item.label}{item.count!==undefined&&<span className={'rounded px-1.5 py-0.5 text-ui-micro '+(tab===item.id?'bg-white/20':'bg-divider-soft text-muted')}>{item.count}</span>}</Button>)}
   </nav>
{tab==='catalog'&&<Segmented label={tx('models.catalog.da140d')} value={catalogView} onChange={onCatalogView} options={[{id:'free',label:tx('models.free.9caae3')},{id:'browse',label:tx('models.providers.a83764')},{id:'huggingface',label:tx('models.hugging.face.f48071')}]}/>}
  {tab==='account'&&<Segmented label={tx('models.account.connection.61fc1c')} value={accountView} onChange={onAccountView} options={[{id:'cloud',label:tx('models.cloud.66455e')},{id:'oauth',label:tx('models.account.authentication.9d784e')},{id:'connect',label:tx('models.provider.connection.1673a2')}]}/>}
   <Button type="button" onClick={onAdd} className="ml-auto inline-flex h-8 shrink-0 items-center gap-2 rounded-lg border border-divider-strong bg-white px-3 text-ui-tiny font-semibold text-ink-soft hover:bg-surface-soft"><Plus size={14}/> {t('models.apiAdd')}</Button>
   {tab==='mine'&&<><div className="relative min-w-[180px] flex-1 sm:max-w-[280px]"><Search size={14} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted"/><TextInput value={query} onChange={e=>onQuery(e.target.value)} placeholder={t('models.providerSearch')} className="!pl-8 !text-ui-xs"/></div>
    {<div className="flex flex-nowrap gap-1">{(['all','free','cloud','local'] as const).map(value=><Button variant="bare" key={value} type="button" onClick={()=>onCategory(value)} className={'rounded-lg border px-2.5 py-1.5 text-ui-tiny font-semibold '+(category===value?'border-brand bg-status-danger-surface text-brand-hover':'border-divider bg-white text-muted')}>{value==='local'?tx('models.local.1ccfa5'):t(value==='all'?'models.filter.all':value==='free'?'models.filter.free':'models.filter.cloud')}</Button>)}</div>}</>}
  </div>
 </>
}

export function MineSection({providers,presets,allProviders,counts,savedId,onProbe,onSettings,onOpen,onRegister,endpointOutdated}:{providers:Provider[];presets:ProviderPreset[];allProviders:Provider[];counts:Record<string,{list:string[];error?:string;info?:string;busy?:boolean}>;savedId:string;onProbe:(provider:Provider)=>Promise<void>;onSettings:(provider:Provider)=>void;onOpen:(provider?:Provider)=>void;onRegister:(preset:PresetGridItem)=>void;endpointOutdated:(provider:Provider)=>boolean}){
 useLocale()
 const visibleProviders=providers,visiblePresets=presets
 return <section className="rounded-2xl border border-divider bg-surface p-5 shadow-quiet">
   <div className="mb-4 flex flex-wrap items-center justify-between gap-3"><h2 className="m-0 text-ui-base font-semibold text-ink-soft">{tx('models.registered.connections.d18c2b')}</h2><span className="text-ui-tiny text-muted">{tx('models.v0.connections.5ce993',{v0:visibleProviders.length})}</span></div>

   <RegisteredProviders providers={visibleProviders} counts={counts} savedId={savedId} onProbe={onProbe} onSettings={onSettings}/>

   <div><h3 className="m-0 flex min-h-9 items-center text-ui-xs font-medium text-muted">{tx('models.providers.and.runners.you.can.connect.v0.d92c9d',{v0:visiblePresets.length})}</h3>
   <ProviderPresetGrid presets={visiblePresets} providers={allProviders} onOpen={onOpen} onRegister={onRegister} showEndpoint endpointOutdated={endpointOutdated} endpointOutdatedText={t('models.endpointOutdated')}/>
   </div>

  </section>
}
