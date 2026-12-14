import {useCallback,useEffect,useMemo,useRef,useState} from 'react'
import {Check,X} from 'lucide-react'
import {get,type Agent,type ModelOption,type Provider} from '../../api'
import {Button,TextArea,TextInput,SelectInput} from '../../components/Primitives'
import {FormField} from '../../components/UI'
import {ReasoningSelect} from '../../components/ReasoningSelect'
import {t,useLocale} from '../../i18n'
import {translateError} from '../../i18n/errors'
import {MAX_ROOM_PARTICIPANTS,modes,noteCls,settingsFieldCls,Avatar,RosterHeading,SettingCheck,type RoomDraft,type RoomModel,type RoutingMode} from './roomShared'

export function RoomSettings({value,onChange,agents,providers,disabled=false,layout='stack'}:{value:RoomDraft;onChange:(value:RoomDraft)=>void;agents:Agent[];providers:Provider[];disabled?:boolean;layout?:'stack'|'grid'}){
 useLocale()
 const toggle=(id:string)=>onChange({...value,agentIds:value.agentIds.includes(id)?value.agentIds.filter(item=>item!==id):[...value.agentIds,id]})
 // Speakers sharing one route hit that provider's rate limit together, which
 // looks like "the group stopped answering". Name it before the first message.
 const routes=new Set(
  (value.models.length
   ?value.models
   :agents.filter(agent=>value.agentIds.includes(agent.id)).map(agent=>({providerId:agent.providerId,model:agent.model}))
  ).filter(entry=>entry.providerId&&entry.model).map(entry=>entry.providerId+'|'+entry.model)
 )
 const sharesOneRoute=value.agentIds.length>1&&routes.size===1
 return <div className={(layout==='grid'?'grid grid-cols-2 gap-5 max-[840px]:grid-cols-1':'flex flex-col gap-[15px]')+' '+settingsFieldCls}>
  <FormField label={t('rooms.name')}><TextInput value={value.name} onChange={e=>onChange({...value,name:e.target.value})} placeholder={t('rooms.namePlaceholder')} disabled={disabled}/></FormField>
  <FormField label={t('rooms.topic')}><TextArea rows={2} value={value.topic} onChange={e=>onChange({...value,topic:e.target.value})} placeholder={t('rooms.topicPlaceholder')} disabled={disabled}/></FormField>
  <FormField label={t('rooms.ownerName')}><TextInput value={value.ownerName} onChange={e=>onChange({...value,ownerName:e.target.value})} placeholder={t('rooms.me')} disabled={disabled}/></FormField>
  <RosterHeading title={t('rooms.roster')} meta={t('rooms.rosterCount',{count:value.agentIds.length,max:MAX_ROOM_PARTICIPANTS})} className={layout==='grid'?'col-span-full':''}/>
  <div className={'-mt-2 grid gap-[5px] overflow-auto '+(layout==='grid'?'col-span-full max-h-[220px] grid-cols-3 max-[840px]:grid-cols-2':'max-h-[255px]')}>{agents.map((agent,index)=>{const checked=value.agentIds.includes(agent.id);const unavailable=disabled||(!checked&&value.agentIds.length>=MAX_ROOM_PARTICIPANTS);return <label key={agent.id} className={'flex min-h-11 cursor-pointer flex-row items-center gap-[9px] rounded-[9px] border px-2.5 py-2 '+(checked?'border-divider-warm bg-surface-active':'border-divider bg-surface')}><input type="checkbox" className="size-4 shrink-0 accent-brand" checked={checked} disabled={unavailable} onChange={()=>toggle(agent.id)}/><Avatar agent={agent} size="small" index={index}/><span className="flex min-w-0 flex-1 flex-col gap-px"><strong className="text-ui-xs font-semibold text-muted-strong">{agent.name}</strong><small className={'truncate text-ui-tiny text-muted '+(layout==='grid'?'max-w-[170px]':'max-w-[185px]')}>{[providers.find(provider=>provider.id===agent.providerId)?.name||agent.providerId,agent.model].filter(Boolean).join(' · ')||t('rooms.defaultModel')}</small></span>{checked&&<Check size={14} className="text-muted"/>}</label>})}{!agents.length&&<p className={noteCls}>{t('rooms.noAgents')}</p>}</div>
  <FormField label={t('rooms.mode')}><SelectInput value={value.routingMode} onChange={e=>onChange({...value,routingMode:e.target.value as RoutingMode})} disabled={disabled}>{Object.entries(modes).map(([key,item])=><option key={key} value={key}>{t(item.label)}</option>)}</SelectInput><small className={noteCls}>{t(modes[value.routingMode].description)}</small></FormField>
  <FormField label={t('rooms.reasoning')} hint={t('rooms.reasoningHint')}><ReasoningSelect value={value.reasoningEffort} onChange={reasoningEffort=>onChange({...value,reasoningEffort})} defaultLabel={t('rooms.reasoningDefault')} disabled={disabled}/></FormField>
  <SettingCheck checked={value.autoLearning} onChange={autoLearning=>onChange({...value,autoLearning})} disabled={disabled} title={t('rooms.autoLearn')} description={t('rooms.autoLearnDesc')}/>
  <RoomModelPicker value={value.models} onChange={models=>onChange({...value,models})} providers={providers} disabled={disabled}/>
  <SettingCheck checked={value.autoModels} onChange={autoModels=>onChange({...value,autoModels})} disabled={disabled} title={t('rooms.autoModels')} description={value.models.length?t('rooms.autoModelsOverridden'):t('rooms.autoModelsDesc')}/>
  {sharesOneRoute&&<p className="-mt-1.5 mb-0 text-ui-micro leading-[1.65] text-brand-warm">{t('rooms.modelsShareOne',{count:value.agentIds.length})}</p>}
  <SettingCheck checked={value.toolsEnabled} onChange={toolsEnabled=>onChange({...value,toolsEnabled})} disabled={disabled} title={t('rooms.tools')} description={t('rooms.toolsDesc')}/>
 </div>
}


export function RoomModelPicker({value,onChange,providers,disabled=false}:{value:RoomModel[];onChange:(models:RoomModel[])=>void;providers:Provider[];disabled?:boolean}){
 useLocale()
 const available=providers.filter(provider=>provider.enabled!==false)
 // Open on the provider the room already uses, so an old selection is visible
 // instead of an unrelated provider's unchecked list.
 const [providerId,setProviderId]=useState(()=>value[0]?.providerId||available[0]?.id||'')
 const [catalog,setCatalog]=useState<Record<string,ModelOption[]>>({})
 const [loading,setLoading]=useState<Record<string,boolean>>({})
 const [offerError,setOfferError]=useState<Record<string,string>>({})
 const requested=useRef(new Set<string>())
 const loadCatalog=useCallback((id:string)=>{
  if(!id||requested.current.has(id))return
  requested.current.add(id)
  setLoading(previous=>({...previous,[id]:true}))
  setOfferError(previous=>({...previous,[id]:''}))
  get<ModelOption[]>('/api/providers/'+encodeURIComponent(id)+'/models')
   .then(models=>setCatalog(previous=>({...previous,[id]:models})))
   .catch(reason=>{
    // A failed read must stay retryable.
    requested.current.delete(id)
    setOfferError(previous=>({...previous,[id]:(reason as Error).message}))
   })
   .finally(()=>setLoading(previous=>({...previous,[id]:false})))
 },[])
 // Selected models keep their provider name even when another provider is open.
 const needed=useMemo(()=>Array.from(new Set([providerId,...value.map(item=>item.providerId)].filter(Boolean))),[providerId,value])
 useEffect(()=>{needed.forEach(loadCatalog)},[needed,loadCatalog])
 const providerName=(id:string)=>providers.find(provider=>provider.id===id)?.name||id
 const has=(provider:string,model:string)=>value.some(item=>item.providerId===provider&&item.model===model)
 const effortOf=(model:string)=>value.find(item=>item.providerId===providerId&&item.model===model)?.reasoningEffort||''
 const setEffort=(model:string,effort:string)=>onChange(value.map(item=>item.providerId===providerId&&item.model===model?{...item,reasoningEffort:effort||undefined}:item))
 const toggle=(model:string)=>onChange(has(providerId,model)?value.filter(item=>!(item.providerId===providerId&&item.model===model)):[...value,{providerId,model}])
 const remove=(provider:string,model:string)=>onChange(value.filter(item=>!(item.providerId===provider&&item.model===model)))
 const models=(catalog[providerId]||[]).filter(item=>item.id)
 const picked=value.filter(item=>item.providerId===providerId).length
 const currentProvider=available.find(provider=>provider.id===providerId)
 return <div className="col-span-full flex flex-col gap-2">
  <RosterHeading title={t('rooms.models')} meta={t('rooms.modelsSelected',{count:value.length})}/>
  <small className={noteCls}>{t('rooms.modelsDesc')}</small>
  {value.length
   ? <div className="flex max-h-[132px] flex-wrap gap-1 overflow-auto p-px" role="list" aria-label={t('rooms.modelsActive')}>
     {value.map(item=>{
      const known=catalog[item.providerId]?.find(model=>model.id===item.model)
      // A check whose provider no longer offers the model must still be visible
      // and removable; otherwise the room keeps routing to a dead route.
      // A device relay names its own models; only a hosted catalogue proves absence.
      const stale=Array.isArray(catalog[item.providerId])&&!known&&!item.model.toLowerCase().startsWith('device/')
      const label=known?.name||item.model
      const provider=providerName(item.providerId)
      return <span key={item.providerId+'|'+item.model} role="listitem" className={'inline-flex max-w-full min-w-0 items-center gap-1 rounded-full border bg-surface py-[3px] pr-1 pl-2 '+(stale?'border-dashed border-brand-warm':'border-divider-strong')} title={stale?t('rooms.modelsStale'):provider+' · '+label}>
       <small className={'max-w-24 truncate text-ui-micro '+(stale?'text-brand-warm':'text-muted')}>{provider}</small><strong className={'max-w-[150px] truncate text-ui-micro font-semibold '+(stale?'text-brand-warm':'text-muted-strong')}>{label}</strong>
       <button type="button" className="relative grid size-[18px] shrink-0 place-items-center rounded-full border-0 bg-divider-quiet text-muted after:absolute after:-inset-2 after:content-[''] hover:bg-surface-warm hover:text-ink-muted disabled:opacity-40" disabled={disabled} aria-label={t('rooms.modelsRemove',{name:label})} title={t('rooms.modelsRemove',{name:label})} onClick={()=>remove(item.providerId,item.model)}><X size={11}/></button>
      </span>
     })}
    </div>
   : <p className="m-0 flex items-center gap-[5px] text-ui-micro !leading-[1.6] text-muted"><Check size={12} className="shrink-0 text-status-success"/> {t('rooms.modelsFromAgents')}</p>}
  <div className="flex items-center gap-1.5">
   <SelectInput className="min-w-0 flex-1" aria-label={t('rooms.modelsProvider')} value={providerId} onChange={e=>setProviderId(e.target.value)} disabled={disabled||!available.length}>{available.map(provider=><option key={provider.id} value={provider.id}>{provider.name}</option>)}</SelectInput>
   <Button size="sm" variant="ghost" onClick={()=>onChange([...value,...models.filter(item=>!has(providerId,item.id)).map(item=>({providerId,model:item.id}))])} disabled={disabled||!models.length}>{t('rooms.modelsAll')}</Button>
   <Button size="sm" variant="ghost" onClick={()=>onChange(value.filter(item=>item.providerId!==providerId))} disabled={disabled||!picked}>{t('rooms.modelsNone')}</Button>
  </div>
  {loading[providerId]&&<p className={noteCls}>{t('rooms.modelsLoading')}</p>}
  {!loading[providerId]&&offerError[providerId]&&<p className="text-ui-tiny text-brand-warm">{translateError(offerError[providerId])}</p>}
  {!loading[providerId]&&!offerError[providerId]&&<div className="grid max-h-[260px] grid-cols-1 gap-1 overflow-auto p-0.5">
   {models.map(item=>{const checked=has(providerId,item.id);return <div key={item.id} className={'flex min-w-0 flex-row items-center gap-1.5 rounded-lg border px-2 py-1.5 '+(checked?'border-divider-warm bg-surface-active':'border-divider bg-surface')}>
    <label className="flex min-w-0 flex-1 cursor-pointer flex-row items-center gap-1.5"><input type="checkbox" className="size-[11px] shrink-0 accent-brand" checked={checked} onChange={()=>toggle(item.id)} disabled={disabled}/><span className="min-w-0 flex-1 truncate text-ui-micro text-muted-strong" title={item.id}>{item.name||item.id}</span></label>
    {checked&&<ReasoningSelect className="shrink-0 !w-auto !rounded-md border border-divider-strong bg-surface !px-1 !py-0.5 !text-ui-micro text-muted-strong" value={effortOf(item.id)} onChange={effort=>setEffort(item.id,effort)} model={item} requireCatalog={currentProvider?.kind==='codex'} defaultLabel={t('rooms.models.effortDefault')} disabled={disabled}/>}
    {checked&&<Check size={13} className="shrink-0 text-muted"/>}
   </div>})}
   {!models.length&&<p className={noteCls}>{t('rooms.modelsEmpty')}</p>}
  </div>}
  {value.length>0&&<Button size="sm" variant="ghost" className="!justify-start !p-0 !text-ui-micro !text-muted" onClick={()=>onChange([])} disabled={disabled}>{t('rooms.modelsClear')}</Button>}
  <small className={noteCls}>{t('rooms.modelsHint')}</small>
 </div>
}

