import {KeyRound,LogIn,RefreshCw} from 'lucide-react'
import type {Provider} from '../../api'
import {Button,SelectInput} from '../../components/Primitives'
import {OAuthConnectionCard} from '../../components/OAuthConnectionCard'
import {CliAuthProgress,type CliAuthStatus} from '../../components/CliAuthProgress'
import {providerPresets,type CliCredential,type ProviderPreset} from './providerPresets'
import {t} from '../../i18n'
import {tx} from '../../i18n/uiExtra'

/** Account-authentication (OAuth / CLI login) section of the model hub:
 * per-provider login cards, CLI model choice, device-code and login status. */
export function OAuthSection({cliItems,oauthBusy,openCodeAuthProvider,setOpenCodeAuthProvider,cliAuth,goProvider,providers,counts,cliModelCatalog,cliModelSelection,setCliModelSelection,cliModelBusy,deviceCode,loginPending,loginUrl,loginMessage,startCodexLogin,startCodexDevice,startCliLogin,connectOpencodeGo,importCli,openPreset,fetchCliModels,saveCliModel,probe,onRefreshCli,onShowMine,sendCliInput,cancelCliAuth}:{
 cliItems:CliCredential[];oauthBusy:string;openCodeAuthProvider:string;setOpenCodeAuthProvider:(value:string)=>void;
 cliAuth:CliAuthStatus|null;goProvider:Provider|undefined;providers:Provider[];
 counts:Record<string,{list:string[];error?:string;info?:string;busy?:boolean}>;
 cliModelCatalog:Record<string,string[]>;cliModelSelection:Record<string,string>;
 setCliModelSelection:(updater:(old:Record<string,string>)=>Record<string,string>)=>void;cliModelBusy:string;
 deviceCode:{userCode:string;verificationUrl:string}|null;loginPending:boolean;loginUrl:string;loginMessage:string;
 startCodexLogin:()=>Promise<void>;startCodexDevice:()=>Promise<void>;startCliLogin:(source:string)=>Promise<void>;
 connectOpencodeGo:()=>void;importCli:(source:string)=>Promise<void>;openPreset:(preset:ProviderPreset)=>void;
 fetchCliModels:(source:string)=>Promise<void>;saveCliModel:(source:string)=>Promise<void>;
 probe:(provider:Provider)=>Promise<void>;onRefreshCli:()=>void;onShowMine:()=>void;
 sendCliInput:(input:string)=>Promise<void>;cancelCliAuth:()=>Promise<void>}){
 return <section className="rounded-2xl border border-divider bg-surface p-5 shadow-quiet">
   <div className="mb-4"><h2 className="m-0 text-ui-lg font-bold text-ink">{t('models.oauth.title')}</h2><p className="mt-1 text-ui-xs text-muted">{t('models.oauth.desc')}</p></div>
   <div className="grid grid-cols-1 items-start gap-3 md:grid-cols-2">
    {cliItems.map(item=><OAuthConnectionCard
     key={item.id}
     title={item.name}
     status={item.connected?tx('models.connected.to.dominion.0362ce'):item.available?tx('models.login.confirmed.8ba2ef'):tx('models.login.required.1a283d')}
     statusTone={item.connected?'connected':item.available?'available':'disconnected'}
     accountId={item.accountId}
     model={item.model}
     hint={item.hint}
    >
     {item.id==='codex'&&<>
      <Button type="button" variant="primary" size="sm" disabled={Boolean(oauthBusy)} onClick={()=>void startCodexLogin()}><LogIn size={13}/> {item.connected?tx('models.log.in.again.6e00aa'):tx('models.browser.login.5df503')}</Button>
      <Button type="button" variant="secondary" size="sm" disabled={Boolean(oauthBusy)} onClick={()=>void startCodexDevice()}><KeyRound size={13}/> {tx('models.device.code.login.2348c8')}</Button>
     </>}
     {item.id==='opencode'&&<SelectInput aria-label={tx('models.opencode.login.provider.cab1a5')} className="!w-auto !min-w-[128px] !py-1 !text-ui-xs" value={openCodeAuthProvider} onChange={event=>setOpenCodeAuthProvider(event.target.value)}>
      <option value="openai">OpenAI</option><option value="anthropic">Anthropic</option><option value="google">Google</option><option value="github-copilot">GitHub Copilot</option>
     </SelectInput>}
     {item.loginMethod==='browser-cli'&&<Button type="button" variant="primary" size="sm" disabled={Boolean(oauthBusy)||Boolean(cliAuth&&!['completed','failed','cancelled'].includes(cliAuth.status))} onClick={()=>void startCliLogin(item.id)}>{oauthBusy==='login-'+item.id?<RefreshCw size={13} className="animate-spin"/>:<LogIn size={13}/>} {item.available?tx('models.browser.re.login.0bd55c'):tx('models.browser.login.5df503')}</Button>}
     {item.id==='opencode-go'&&<Button type="button" variant="primary" size="sm" onClick={connectOpencodeGo}><KeyRound size={13}/> {goProvider?tx('models.key.model.settings.cc524d'):tx('models.connect.api.key.3aadb7')}</Button>}
     {item.supported&&(item.importAvailable??item.available)&&<Button type="button" variant="secondary" size="sm" disabled={Boolean(oauthBusy)} onClick={()=>void importCli(item.id)}><KeyRound size={13}/> {item.id==='opencode-go'?tx('models.import.existing.key.8e60d8'):tx('models.import.existing.authentication.ea9d88')}</Button>}
     {(item.id==='claude'||item.id==='gemini')&&<Button type="button" variant="secondary" size="sm" onClick={()=>openPreset(providerPresets.find(p=>p.name===(item.id==='claude'?'Anthropic':'Google Gemini'))!)}><KeyRound size={13}/> {tx('models.separate.api.connection.optional.a018a9')}</Button>}
     {item.connected&&['claude','gemini','opencode'].includes(item.id)&&<div className="flex w-full flex-wrap items-center gap-2 rounded-lg border border-divider bg-white p-2">
      <SelectInput aria-label={tx('models.select.model.to.use.for.v0.39b587',{v0:item.name})} className="min-w-[145px] flex-1 !py-1 !text-ui-xs"
       value={cliModelSelection[item.id]||item.model||'default'}
       onChange={event=>setCliModelSelection(old=>({...old,[item.id]:event.target.value}))}>
       {(!cliModelCatalog[item.id]?.length)&&<option value={item.model||'default'}>{item.model||tx('models.default.model.4e1425')}</option>}
       {(cliModelCatalog[item.id]||[]).map(model=><option key={model} value={model}>{model}</option>)}
      </SelectInput>
      <Button size="sm" type="button" variant="ghost" disabled={Boolean(cliModelBusy)} onClick={()=>void fetchCliModels(item.id)}><RefreshCw size={13}/> {tx('models.fetch.models.7f1a96')}</Button>
      <Button size="sm" type="button" variant="secondary" disabled={Boolean(cliModelBusy)} onClick={()=>void saveCliModel(item.id)}>{tx('models.apply.model.9c4258')}</Button>
      <a className="rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white" href={'#/chat?provider=cli-'+item.id+'&model='+encodeURIComponent(cliModelSelection[item.id]||item.model||'default')}>{tx('models.start.chat.0330b1')}</a>
     </div>}
     {item.id==='codex'&&item.connected&&<Button type="button" variant="ghost" size="sm" onClick={()=>{onShowMine();const p=providers.find(p=>p.id==='codex-oauth');if(p)void probe(p)}}><RefreshCw size={13}/> {tx('models.check.models.99ed1c')}</Button>}
     {item.id==='opencode-go'&&goProvider?.hasKey&&<Button type="button" variant="ghost" size="sm" disabled={counts[goProvider.id]?.busy} onClick={()=>void probe(goProvider)}><RefreshCw size={13}/> {tx('models.check.models.99ed1c')}</Button>}
     <Button type="button" variant="ghost" size="sm" disabled={Boolean(oauthBusy)} onClick={()=>void onRefreshCli()}><RefreshCw size={13}/> {tx('models.refresh.status.5a527e')}</Button>
    </OAuthConnectionCard>)}
   </div>
   {cliAuth&&<CliAuthProgress session={cliAuth} onInput={sendCliInput} onCancel={cancelCliAuth}/>}
   {deviceCode&&<div className="mt-3 rounded-xl border border-divider-strong bg-surface-soft px-4 py-3"><div className="text-ui-tiny text-muted">{t('models.oauth.deviceHint')}</div><div className="my-2 font-mono text-ui-hero font-bold tracking-[.18em] text-brand-hover">{deviceCode.userCode}</div><a className="text-ui-tiny font-semibold text-brand hover:underline" href={deviceCode.verificationUrl} target="_blank" rel="noreferrer">{t('models.oauth.openDevice')}</a></div>}
   {loginPending&&!deviceCode&&<p className="mt-3 rounded-xl border border-divider bg-surface-active px-3 py-2 text-ui-tiny text-muted">{t('models.oauth.loginHint')}{loginUrl&&<> · <a className="font-semibold text-brand hover:underline" href={loginUrl} target="_blank" rel="noreferrer">{t('models.oauth.openBrowser')}</a></>}</p>}
   {loginMessage&&<p className="mt-3 rounded-xl border border-divider bg-surface-soft px-3 py-2 text-ui-tiny text-status-success">{loginMessage}</p>}
  </section>
}
