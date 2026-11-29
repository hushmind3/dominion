import type {Provider} from '../../api'
import {Button} from '../../components/Primitives'
import {t,type LocaleKey} from '../../i18n'

export type PresetGridItem={name:string;baseUrl:string;category:'free'|'cloud'|'local';free?:boolean;local:boolean;integration?:string}

type Props={
 presets:PresetGridItem[]
 providers:Provider[]
 onOpen:(provider:Provider)=>void
 onRegister:(preset:PresetGridItem)=>void
 showEndpoint?:boolean
 endpointOutdated?:(provider:Provider)=>boolean
 endpointOutdatedText?:string
}

const sameProvider=(provider:Provider,preset:PresetGridItem)=>
 provider.name===preset.name||provider.baseUrl.replace(/\/$/,'')===preset.baseUrl.replace(/\/$/,'')

export function ProviderPresetGrid({presets,providers,onOpen,onRegister,showEndpoint=false,endpointOutdated,endpointOutdatedText}:Props){
 const label=(key:LocaleKey)=>t(key)
 return <>
  <div className="grid max-h-[460px] grid-cols-1 gap-2 overflow-auto sm:grid-cols-2 xl:grid-cols-3">
   {presets.map(preset=>{
    const existing=providers.find(provider=>sameProvider(provider,preset))
    const needsKey=Boolean(existing&&!preset.free&&(!preset.local||preset.integration==='freellmapi')&&existing.hasKey===false)
    const categoryLabel=preset.category==='free'&&preset.free?label('models.filter.free'):preset.category==='local'?label('models.filter.local'):label('models.filter.cloud')
    const status=existing?(endpointOutdated?.(existing)?endpointOutdatedText||label('models.needKey'):needsKey?label('models.needKey'):existing.enabled===false?label('models.off'):label('models.registered')):(preset.free?label('models.freeProvider'):preset.integration==='freellmapi'?label('models.integrationKey'):preset.local?label('models.local'):label('models.needKey'))
    return <article key={preset.name} className="flex min-w-0 flex-col gap-2 rounded-xl border border-divider-soft bg-surface-soft px-3 py-3">
     <div className="flex items-start justify-between gap-2"><div className="min-w-0"><strong className="block truncate text-[12px] text-ink-soft">{preset.name}</strong>{showEndpoint&&<small className="block truncate text-[10px] text-muted-faint">{preset.baseUrl.replace(/^https?:\/\//,'')}</small>}</div><span className={'shrink-0 rounded px-1.5 py-0.5 text-[9px] font-bold '+(preset.category==='free'?'bg-emerald-50 text-emerald-700':preset.category==='local'?'bg-feature-violet-surface text-feature-violet':'bg-divider-quiet text-muted-medium')}>{categoryLabel}</span></div>
     <div className="flex items-center justify-between gap-2"><small className="min-w-0 truncate text-[10px] text-muted-faint">{status}</small><Button type="button" variant={existing?'secondary':'primary'} onClick={()=>existing?onOpen(existing):onRegister(preset)} className="!px-2.5 !py-1 !text-[11px]">{existing?(needsKey?label('models.keyInput'):label('models.settings')):label('models.register')}</Button></div>
    </article>
   })}
  </div>
  {!presets.length&&<p className="py-8 text-center text-[12px] text-muted-faint">{label('models.noPreset')}</p>}
 </>
}
