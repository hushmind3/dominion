import {Check,RefreshCw,ShieldCheck,X} from 'lucide-react'
import type {Provider} from '../../api'
import {Button,PresetChoice,SelectInput,TextInput} from '../../components/Primitives'
import {Folded,FormField,Notice} from '../../components/UI'
import {DialogBackdrop,DialogPanel} from '../../components/Dialog'
import {ModelPicker} from '../../components/ModelPicker'
import {ReasoningSelect} from '../../components/ReasoningSelect'
import type {useProviderModels} from '../../hooks/useProviderModels'
import {freeTierRequestsPerMinute,type ProviderPreset} from './providerPresets'
import {t} from '../../i18n'
import {tx} from '../../i18n/uiExtra'

export type ProviderForm={
 name:string;baseUrl:string;kind:string;apiKey:string;local:boolean;modelId:string;defaultModel:string;
 reflection:boolean;rpm:string;accountId:string;defaultEffort:string;vision:boolean;
 allowRemoteFallback:boolean;allowCredentialedFallback:boolean}
export type ProviderFormSetters={[K in keyof ProviderForm]:(value:ProviderForm[K])=>void}

/** Provider connection dialog: preset key entry or full edit form, with
 * secondary controls folded behind detail blocks. */
export function ProviderConnectionModal({edit,presetMode,integration,freePreset,endpointUpdate,form,set,editModels,error,testResult,testBusy,saving,needsNewKey,onClose,onDisconnect,onTest,onSave}:{
 edit:Provider|null;presetMode:boolean;integration:ProviderPreset['integration'];freePreset:boolean;
 endpointUpdate:string|undefined;form:ProviderForm;set:ProviderFormSetters;
 editModels:ReturnType<typeof useProviderModels>;error:string;
 testResult:{ok:boolean;message:string}|null;testBusy:boolean;saving:boolean;needsNewKey:boolean;
 onClose:()=>void;onDisconnect:()=>void;onTest:()=>void;onSave:()=>void}){
 const {name,baseUrl,kind,apiKey,local,modelId,defaultModel,reflection,rpm,accountId,defaultEffort,vision,allowRemoteFallback,allowCredentialedFallback}=form
 const setName=set.name,setBaseUrl=set.baseUrl,setKind=set.kind,setApiKey=set.apiKey,setLocal=set.local
 const setModelId=set.modelId,setDefaultModel=set.defaultModel,setReflection=set.reflection,setRpm=set.rpm
 const setAccountId=set.accountId,setDefaultEffort=set.defaultEffort,setVision=set.vision
 const setAllowRemoteFallback=set.allowRemoteFallback,setAllowCredentialedFallback=set.allowCredentialedFallback
 const close=onClose,disconnect=onDisconnect,testConnection=onTest,save=onSave
 return <DialogBackdrop onDismiss={close}><DialogPanel size="default">
   <div className="flex items-center justify-between border-b border-divider-soft p-4"><h2 className="text-ui-body font-bold">{presetMode&&!edit?name+' '+t('models.editConnection'):edit?t('models.editConnection'):t('models.addConnection')}</h2><Button size="icon" variant="ghost" aria-label={t('models.close')} onClick={close} disabled={saving}><X size={16}/></Button></div>
   <div className="grid gap-3 p-4">
    {edit&&endpointUpdate&&<p role="status" className="rounded-lg border border-status-warning/40 bg-status-warning-surface px-3 py-2 text-ui-xs text-status-warning-ink">{t('models.endpointMigrated')}{edit.name==='Hyperbolic'?' '+t('models.endpointNewKey'):''}</p>}
    {presetMode&&!edit?<>
     <div className="rounded-xl border border-divider-soft bg-surface-soft p-3">
      <strong className="block text-ui-sm text-ink-soft">{name}</strong>
     </div>
     {integration==='freellmapi'&&<FormField label={t('models.dlg.freeServer')}><TextInput value={baseUrl} onChange={e=>setBaseUrl(e.target.value)}/></FormField>}
     {baseUrl.includes('ACCOUNT_ID')&&<FormField label={t('models.dlg.accountId')} hint={t('models.dlg.accountIdHint')}><TextInput value={accountId} onChange={e=>setAccountId(e.target.value)} placeholder="a1b2c3d4e5f6..."/></FormField>}
     {(baseUrl.includes('ACCOUNT_ID')||baseUrl.includes('cloudflare.com'))&&<a className="text-ui-tiny font-semibold text-brand hover:underline" href="https://dash.cloudflare.com/profile/api-tokens" target="_blank" rel="noreferrer">{t('models.dlg.createCfToken')}</a>}
     {freePreset?<p className="text-ui-tiny leading-5 text-muted">{t('models.freeNote')}</p>:<FormField label={integration==='freellmapi'?t('models.dlg.integrationKey'):local?t('models.dlg.apiKeyOptional'):t('models.dlg.apiKey')} hint={integration==='freellmapi'?t('models.dlg.integrationHint'):undefined}><TextInput autoFocus type="password" value={apiKey} onChange={e=>setApiKey(e.target.value)} placeholder={t('models.dlg.pasteKey')}/></FormField>}
    </>:<>
     <FormField label={t('models.dlg.connectionName')} hint={t('models.dlg.connectionNameHint')}><TextInput value={name} onChange={e=>setName(e.target.value)} placeholder={t('models.dlg.connectionNamePlaceholder')}/></FormField>
     {baseUrl.includes('ACCOUNT_ID')&&<FormField label={t('models.dlg.accountId')} hint={t('models.dlg.accountIdHint')}><TextInput value={accountId} onChange={e=>setAccountId(e.target.value)} placeholder="a1b2c3d4e5f6..."/></FormField>}
     <Folded label={tx('models.details.744c6c')}><div className="mt-3 grid gap-3">
     <FormField label={t('models.dlg.serverUrl')}><TextInput value={baseUrl} onChange={e=>setBaseUrl(e.target.value)}/></FormField>
     <FormField label={t('models.dlg.apiMode')}><SelectInput value={kind} onChange={e=>setKind(e.target.value)}><option value="openai">{t('models.dlg.openaiCompat')}</option><option value="anthropic">Anthropic</option><option value="codex">{tx('models.codex.account.login.17e44c')}</option><option value="ollama">Ollama</option></SelectInput></FormField>
     {kind==='codex'&&edit&&<FormField label={tx('models.codex.default.model.f15e60')} hint={tx('models.choose.from.your.account.model.list.if.no.mo.c37878')}><ModelPicker providerId={edit.id} catalogue={editModels} value={defaultModel} onChange={model=>{setDefaultModel(model);setDefaultEffort('')}} className="w-full"/></FormField>}
     <FormField label={t('chat.reasoningEffort')} hint={tx('models.the.default.used.when.an.agent.or.conversati.f02c0c')}><ReasoningSelect value={defaultEffort} onChange={setDefaultEffort} model={editModels.value.find(item=>item.id===(defaultModel||edit?.model))} requireCatalog={kind==='codex'}/></FormField>
     </div></Folded>
     {kind!=='codex'&&<FormField label={t('models.dlg.apiKey')}><TextInput type="password" value={apiKey} onChange={e=>setApiKey(e.target.value)} placeholder={edit?.hasKey?t('models.dlg.keepKey'):t('models.dlg.keyIfNeeded')}/></FormField>}
     <Folded label={tx('models.show.more.dcd42d')}><div className="mt-3 grid gap-3">
     <label className="flex items-center gap-2 text-ui-xs"><TextInput type="checkbox" checked={local} onChange={e=>setLocal(e.target.checked)}/> {t('models.dlg.localServer')}</label>
     <label className="flex items-center gap-2 text-ui-xs"><TextInput type="checkbox" checked={vision} onChange={e=>setVision(e.target.checked)}/> {t('models.dlg.vision')}</label>
     <p className="-mt-2 text-ui-tiny leading-5 text-muted">{t('models.dlg.visionHint')}</p>
     <div className="rounded-xl border border-divider-soft bg-surface-muted p-3">
      <p className="mb-2 text-ui-xs font-semibold">{t('models.dlg.fallbackPrivacy')}</p>
      <label className="flex items-start gap-2 text-ui-xs"><TextInput type="checkbox" checked={allowRemoteFallback} onChange={e=>setAllowRemoteFallback(e.target.checked)}/>{t('models.dlg.allowRemoteFallback')}</label>
      <label className="mt-2 flex items-start gap-2 text-ui-xs"><TextInput type="checkbox" checked={allowCredentialedFallback} onChange={e=>setAllowCredentialedFallback(e.target.checked)}/>{t('models.dlg.allowCredentialedFallback')}</label>
      <p className="mt-2 text-ui-tiny leading-5 text-muted">{t('models.dlg.fallbackPrivacyHint')}</p>
     </div>
     {edit&&<div className="rounded-xl border border-brand-wash bg-surface-muted p-3">
      <p className="m-0 text-ui-xs font-semibold">{t('models.dlg.reflection')}</p>
      <label className="my-2 flex items-center gap-2 text-ui-xs"><TextInput type="checkbox" checked={reflection} onChange={e=>setReflection(e.target.checked)}/> {t('models.dlg.useReflection')}</label>
      {reflection&&<FormField label={t('models.dlg.reflectionModel')} hint={t('models.dlg.reflectionHint')}>
       {baseUrl.trim()===edit.baseUrl&&kind===edit.kind&&!apiKey.trim()
        ?<ModelPicker providerId={edit.id} value={modelId} onChange={setModelId} className="w-full"/>
        :<TextInput value={modelId} onChange={e=>setModelId(e.target.value)} placeholder={t('models.dlg.modelIdPlaceholder')}/>}
      </FormField>}
     </div>}
     </div></Folded>
    </>}
    <Folded label={tx('models.default.model.speed.d049af')}><div className="mt-3 grid gap-3">
    {kind!=='codex'&&<FormField label={tx('models.default.model.4e1425')} hint={tx('models.after.registering.a.key.choose.from.the.mode.46ef80')}>
     <div className="grid gap-2">
      {edit?.hasKey&&baseUrl.trim()===edit.baseUrl&&kind===edit.kind&&<ModelPicker providerId={edit.id} value={defaultModel} onChange={setDefaultModel} className="w-full"/>}
      <TextInput value={defaultModel} onChange={e=>setDefaultModel(e.target.value)} placeholder={integration==='opencode-go'?tx('models.e.g.deepseek.v4.1.flash.f085a7'):t('models.dlg.modelIdPlaceholder')}/>
     </div>
    </FormField>}
    <FormField label={t('models.dlg.rpm')} hint={t('models.dlg.rpmHint')}><PresetChoice ariaLabel={t('models.dlg.rpm')} value={rpm||'0'} onChange={setRpm} options={[{value:String(freeTierRequestsPerMinute),label:t('preset.freeTier')},{value:'30',label:t('preset.normal')},{value:'0',label:t('preset.unlimited')}]}/></FormField>
    </div></Folded>
    {error&&<Notice message={error}/>}
    {testResult&&<div className={'rounded-xl border px-3 py-2 text-ui-xs '+(testResult.ok?'border-divider bg-surface-soft text-status-success':'border-divider-strong bg-surface-soft text-brand-warm')}>{testResult.message}</div>}
   </div>
   <div className="flex justify-end gap-2 border-t border-divider-soft p-4">{edit&&edit.id!=='dominion-native'&&<Button variant="danger" className="mr-auto" disabled={saving} onClick={()=>void disconnect()}>{t('models.disconnect')}</Button>}<Button variant="ghost" disabled={saving||testBusy||!baseUrl.trim()} onClick={()=>void testConnection()}>{testBusy?<RefreshCw size={14} className="animate-spin"/>:<ShieldCheck size={14}/>} {testBusy?t('models.testing'):t('models.test')}</Button><Button onClick={close} disabled={saving}>{t('models.cancel')}</Button><Button variant="primary" disabled={saving||!baseUrl.trim()||(needsNewKey&&!apiKey.trim())} onClick={()=>void save()}><Check size={14}/> {saving?t('models.saving'):t('models.save')}</Button></div>
  </DialogPanel></DialogBackdrop>
}
