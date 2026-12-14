import {useCallback,useEffect,useRef,useState} from 'react'
import {CloudEmailLogin} from './CloudEmailLogin'
import {CloudAppConnections} from './CloudAppConnections'
import {CloudLinkPanel} from './CloudLinkPanel'
import {decodeNativeGoogleFlight,encodeNativeGoogleFlight} from '../utils/cloudAuthFlight'
import {del,get,post} from '../api'
import {tx} from '../i18n/uiExtra'
type GoogleResponse={credential:string}
type IdentityStatus={verified:boolean;verified_at:number|null;provider:string|null}
type PortOneSdk={requestIdentityVerification:(options:Record<string,unknown>)=>Promise<{code?:string;message?:string}>}
declare global {interface Window {PortOne?:PortOneSdk}}
type Billing={plan:string;valid_until:number|null;pro_price_krw:number|null;checkout_enabled:boolean;toss_client_key:string|null;free_daily_limit:number;free_daily_used:number;free_daily_remaining:number;free_quota_reset_utc:string}
type TossPayment={requestPayment:(args:{method:string;amount:{currency:string;value:number};orderId:string;orderName:string;successUrl:string;failUrl:string})=>Promise<void>}
declare global {interface Window {TossPayments?:(key:string)=>{payment:(args:{customerKey:string})=>TossPayment}}}
type GoogleIdentity={accounts:{id:{initialize:(config:{client_id:string;callback:(response:GoogleResponse)=>void})=>void;renderButton:(element:HTMLElement,options:Record<string,unknown>)=>void;disableAutoSelect?:()=>void}}}
declare global {interface Window {google?:GoogleIdentity}}
type Model={id:string;name?:string;free:boolean;provider?:string;input_micro_krw?:number;output_micro_krw?:number}
type CatalogProvider={id:string;name:string;api:string;models:number;doc?:string}
type RemoteModel={id:string;name?:string;context?:number|null;reasoning?:boolean|null;toolCall?:boolean|null}
const catalogProviderKind=(provider:CatalogProvider):'anthropic'|'openai'=>/anthropic/i.test(provider.id+' '+provider.api)?'anthropic':'openai'
const cloudUrl=(import.meta.env.VITE_DOMINION_CLOUD_URL||'').replace(/\/$/,'')
const clientId=import.meta.env.VITE_DOMINION_GOOGLE_CLIENT_ID||''
// The Cloud session lives in localStorage: closing or reopening the window must
// not sign the user out. sessionStorage is still read once to migrate a session
// left by an older build, and cleared on sign-out with the rest.
const SESSION_KEY='dominion_cloud_session'
const readSession=()=>{
 try{return localStorage.getItem(SESSION_KEY)||sessionStorage.getItem(SESSION_KEY)||''}catch{return ''}
}
const writeSession=(value:string)=>{
 try{localStorage.setItem(SESSION_KEY,value)}catch{}
 try{sessionStorage.removeItem(SESSION_KEY)}catch{}
}
const clearSession=()=>{
 try{localStorage.removeItem(SESSION_KEY)}catch{}
 try{sessionStorage.removeItem(SESSION_KEY)}catch{}
}
export function DominionCloudAccount({onProviderAdded,initialTab='cloud',initialProviderId}:{onProviderAdded:()=>Promise<unknown>;initialTab?:'cloud'|'providers';initialProviderId?:string}) {
 const button=useRef<HTMLDivElement>(null)
 const [token,setToken]=useState(()=>readSession())
 const [showLoginOptions,setShowLoginOptions]=useState(false)
 const [googleClientId,setGoogleClientId]=useState(clientId)
 const [desktopClientId,setDesktopClientId]=useState('')
 const [emailReady,setEmailReady]=useState(false)
 const [nativeFlow,setNativeFlow]=useState(()=>decodeNativeGoogleFlight(sessionStorage.getItem('dominion_cloud_google_native_flight')))
 const [billing,setBilling]=useState<Billing|null>(null)
 const [identity,setIdentity]=useState<IdentityStatus|null>(null)
 const [identityBusy,setIdentityBusy]=useState(false)
 const [showCheckout,setShowCheckout]=useState(false)
 const [billingMessage,setBillingMessage]=useState('')
 const [billingBusy,setBillingBusy]=useState(false)
 const [models,setModels]=useState<Model[]>([])
 const [selected,setSelected]=useState('')
 const [modelSearch,setModelSearch]=useState('')
 const [modelFilter,setModelFilter]=useState<'all'|'free'|'paid'>('all')
 const [providerSort,setProviderSort]=useState<'name'|'models'>('name')
 const managementTab=initialTab // Models page owns the one tab line; no duplicate nav here
 const [providerPage,setProviderPage]=useState(0)
 const [providerMinModels,setProviderMinModels]=useState(false)
 const [busy,setBusy]=useState(false)
 const [message,setMessage]=useState('')
 const [catalog,setCatalog]=useState<CatalogProvider[]>([])
 const [catalogSearch,setCatalogSearch]=useState('')
 const [catalogId,setCatalogId]=useState('')
 const [catalogKey,setCatalogKey]=useState('')
 const [catalogModel,setCatalogModel]=useState('')
 const [catalogModelSearch,setCatalogModelSearch]=useState('')
 const [catalogModels,setCatalogModels]=useState<RemoteModel[]>([])
 const [catalogBusy,setCatalogBusy]=useState(false)
 const catalogBrowseSeq=useRef(0)
 const initialCatalogApplied=useRef('')
 const [registered,setRegistered]=useState<{providerId:string;model:string;source:'catalog'|'openrouter'|'cloud'}|null>(null)
 const [routerSelected,setRouterSelected]=useState('')
 const [catalogMessage,setCatalogMessage]=useState('')
 const [routerKey,setRouterKey]=useState('')
 const [routerBusy,setRouterBusy]=useState(false)
 const [routerMessage,setRouterMessage]=useState('')
 const [routerModels,setRouterModels]=useState<RemoteModel[]>([])
 const [routerSearch,setRouterSearch]=useState('')
 // All sign-in methods share one session persistence and hydration path.
 // Keep this callback stable: email polling must not restart on parent rerenders.
 const completeLogin=useCallback(async(session:string,method:'google'|'email')=>{
  writeSession(session)
  setToken(session);setShowLoginOptions(false)
  // Hand the session to the local engine first: it rewrites the bearer token
  // of every already-registered DOMINION Cloud model, so models added by an
  // earlier sign-in stop failing with HTTP 401.
  let rotated=0
  try{const handoff=await post<{updated_providers?:number}>('/api/cloud-link/session',{token:session});rotated=handoff.updated_providers||0}catch{}
  setMessage((method==='google'?tx('cloudacct.signed.in.with.your.google.account.40eefb'):tx('cloudacct.signed.in.with.email.verification.61519f'))
   +(rotated?tx('cloudacct.also.refreshed.the.session.tokens.of.533f21',{v0:rotated}):''))
  try{await Promise.all([fetchModels(session),loadBilling(session)])}
  catch(error){setMessage(tx('cloudacct.signed.in.but.failed.to.load.19517e',{v0:(error as Error).message}))}
 },[])
 const emailLoginComplete=useCallback(async(session:string)=>completeLogin(session,'email'),[completeLogin])
 useEffect(()=>{
  if(!cloudUrl)return
  const controller=new AbortController()
  void fetch(cloudUrl+'/v1/public-config',{signal:controller.signal})
   .then(async response=>{
    const data=await response.json().catch(()=>({})) as {google_client_id?:string|null;google_desktop_client_id?:string|null;providers?:{email?:boolean};error?:string}
    if(!response.ok)throw Error(data.error||tx('cloudacct.could.not.connect.to.the.sign.d871e7'))
    if(!controller.signal.aborted){
     if(typeof data.google_client_id==='string')setGoogleClientId(data.google_client_id)
     if(typeof data.google_desktop_client_id==='string')setDesktopClientId(data.google_desktop_client_id)
     setEmailReady(Boolean(data.providers?.email))
     if(!data.google_client_id&&!data.google_desktop_client_id&&!data.providers?.email)setMessage(tx('cloudacct.sign.in.providers.are.not.set.d334ab'))
    }
   })
   .catch(error=>{if(!controller.signal.aborted)setMessage(tx('cloudacct.failed.to.load.google.sign.in.61f250',{v0:(error as Error).message}))})
  return()=>controller.abort()
 },[])
 const desktopGoogleReady=Boolean(desktopClientId&&['127.0.0.1','localhost'].includes(window.location.hostname))
 async function startNativeGoogle(){
  if(!desktopGoogleReady||nativeFlow||busy)return
  setBusy(true);setMessage('')
  try{
   const started=await post<{id:string;status:string}>('/api/cloud-auth/google/start',{})
   if(!started.id||started.status!=='waiting')throw Error(tx('cloudacct.could.not.start.google.browser.authentication.382ef5'))
   sessionStorage.setItem('dominion_cloud_google_native_flight',encodeNativeGoogleFlight(started.id))
   setNativeFlow(started.id)
   setMessage(tx('cloudacct.choose.your.google.account.in.the.c70563'))
  }catch(error){setMessage((error as Error).message)}finally{setBusy(false)}
 }
 useEffect(()=>{
  if(!nativeFlow)return
  let active=true
  const run=async()=>{
   for(let tries=0;tries<300&&active;tries++){
    await new Promise(resolve=>setTimeout(resolve,1000))
    if(!active)return
    let response:{status:string;token?:string;error?:string}
    try{response=await get('/api/cloud-auth/google/status?id='+encodeURIComponent(nativeFlow))}
    catch(error){
     // Switching to the mail app or restarting the UI can briefly interrupt polling.
     if([404,410].includes(Number((error as {status?:number}).status)))throw error
     continue
    }
    if(response.status==='waiting'||response.status==='processing')continue
    if(response.status!=='done'||!response.token)throw Error(response.error||tx('cloudacct.could.not.complete.google.authentication.b07f19'))
    await completeLogin(response.token,'google')
    sessionStorage.removeItem('dominion_cloud_google_native_flight')
    setNativeFlow('')
    void post('/api/cloud-auth/google/ack',{id:nativeFlow}).catch(()=>{})
    return
   }
   if(active)throw Error(tx('cloudacct.google.authentication.timed.out.please.try.895970'))
  }
  void run().catch(error=>{if(active){sessionStorage.removeItem('dominion_cloud_google_native_flight');setMessage((error as Error).message);setNativeFlow('')}})
  return()=>{active=false}
 },[nativeFlow,completeLogin])
 async function loadBilling(session:string){
  const response=await fetch(cloudUrl+'/v1/billing',{headers:{Authorization:'Bearer '+session}})
  if(!response.ok)throw Error(tx('cloudacct.could.not.load.subscription.information.0962af'))
  setBilling(await response.json())
  const identityResponse=await fetch(cloudUrl+'/v1/identity',{headers:{Authorization:'Bearer '+session}})
  if(identityResponse.ok)setIdentity(await identityResponse.json())
 }
 async function verifyIdentity(){
  if(!token||identityBusy)return
  setIdentityBusy(true);setBillingMessage('')
  try{
   const start=await fetch(cloudUrl+'/v1/identity/start',{method:'POST',headers:{Authorization:'Bearer '+token}})
   const config=await start.json() as {identityVerificationId?:string;storeId?:string;channelKey?:string;error?:string}
   if(!start.ok||!config.identityVerificationId||!config.storeId||!config.channelKey)throw Error(config.error||tx('cloudacct.please.check.the.identity.verification.settings.eb64aa'))
   if(!window.PortOne){
    const script=document.createElement('script');script.src='https://cdn.portone.io/v2/browser-sdk.js'
    await new Promise<void>((resolve,reject)=>{script.onload=()=>resolve();script.onerror=()=>reject(Error(tx('cloudacct.could.not.load.the.identity.verification.3ae4dc')));document.head.appendChild(script)})
   }
   if(!window.PortOne)throw Error(tx('cloudacct.the.identity.verification.sdk.is.unavailable.5f44cc'))
   const result=await window.PortOne.requestIdentityVerification({storeId:config.storeId,channelKey:config.channelKey,identityVerificationId:config.identityVerificationId})
   if(result.code)throw Error(result.message||tx('cloudacct.identity.verification.was.cancelled.or.failed.90e21a'))
   const confirm=await fetch(cloudUrl+'/v1/identity/confirm',{method:'POST',headers:{Authorization:'Bearer '+token,'content-type':'application/json'},body:JSON.stringify({identityVerificationId:config.identityVerificationId})})
   if(!confirm.ok)throw Error(tx('cloudacct.could.not.verify.the.identity.verification.a98fe7'))
   setIdentity({verified:true,verified_at:Math.floor(Date.now()/1000),provider:'portone'})
   setBillingMessage(tx('cloudacct.identity.verification.complete.fceec0'))
  }catch(e){setBillingMessage((e as Error).message)}finally{setIdentityBusy(false)}
 }
 async function startCheckout(){
  if(!token||!billing?.checkout_enabled)return
  if(!identity?.verified){setBillingMessage(tx('cloudacct.please.complete.identity.verification.before.paying.54139d'));return}
  setBillingBusy(true);setBillingMessage('')
  try{
   const response=await fetch(cloudUrl+'/v1/billing/checkout',{method:'POST',headers:{Authorization:'Bearer '+token,'content-type':'application/json'},body:JSON.stringify({plan:'pro'})})
   if(!response.ok)throw Error(tx('cloudacct.failed.to.create.the.payment.order.e8d226'))
   const order=await response.json() as {orderId:string;amount:number;orderName:string;customerKey:string;clientKey:string}
   if(!document.querySelector('script[data-dominion-toss]')){
    const script=document.createElement('script');script.src='https://js.tosspayments.com/v2/standard';script.dataset.dominionToss='1'
    await new Promise<void>((resolve,reject)=>{script.onload=()=>resolve();script.onerror=()=>reject(Error(tx('cloudacct.failed.to.load.the.payment.sdk.725b75')));document.head.appendChild(script)})
   }
   const toss=(window as Window & {TossPayments?:(key:string)=>{payment:(options:{customerKey:string})=>{requestPayment:(options:Record<string,unknown>)=>Promise<void>}}}).TossPayments
   if(!toss)throw Error(tx('cloudacct.the.payment.sdk.is.unavailable.708663'))
   const payment=toss(order.clientKey).payment({customerKey:order.customerKey})
   await payment.requestPayment({method:'CARD',amount:{currency:'KRW',value:order.amount},orderId:order.orderId,orderName:order.orderName,
    successUrl:window.location.origin+window.location.pathname+'?dominionPayment=success',
    failUrl:window.location.origin+window.location.pathname+'?dominionPayment=fail'})
  }catch(e){setBillingMessage((e as Error).message)}finally{setBillingBusy(false)}
 }
 useEffect(()=>{
  // A new window or a restart: restore the session the engine already holds
  // before showing the signed-out login panel.
  if(!cloudUrl||readSession())return
  let active=true
  void get<{token?:string|null}>('/api/cloud-link/session').then(data=>{
   if(!active||!data.token)return
   writeSession(data.token);setToken(data.token)
   void Promise.all([fetchModels(data.token),loadBilling(data.token)]).catch(()=>{})
  }).catch(()=>{})
  return()=>{active=false}
 },[])
 useEffect(()=>{
  const saved=readSession()
  if(!saved||!cloudUrl)return
  const params=new URLSearchParams(window.location.search)
  const outcome=params.get('dominionPayment')
  if(outcome){
   window.history.replaceState(null,'',window.location.pathname+window.location.hash)
   if(outcome==='success'){
    const orderId=params.get('orderId'),paymentKey=params.get('paymentKey'),amount=Number(params.get('amount'))
    if(!orderId||!paymentKey||!Number.isSafeInteger(amount)){setBillingMessage(tx('cloudacct.the.payment.information.is.invalid.b19a01'));return}
    void fetch(cloudUrl+'/v1/billing/confirm',{method:'POST',headers:{Authorization:'Bearer '+saved,'content-type':'application/json'},body:JSON.stringify({orderId,paymentKey,amount})})
     .then(async response=>{if(!response.ok)throw Error(tx('cloudacct.an.error.occurred.while.confirming.the.133ce5',{v0:orderId}));setBillingMessage(tx('cloudacct.payment.confirmed.your.pro.subscription.is.06d885'));await loadBilling(saved)})
     .catch(e=>setBillingMessage((e as Error).message))
   }else setBillingMessage(tx('cloudacct.the.payment.was.cancelled.or.failed.e29138'))
  }
  void Promise.all([fetchModels(saved),loadBilling(saved)]).catch(()=>{clearSession();setToken('')})
 },[])
  async function fetchModels(session:string){
  const response=await fetch(cloudUrl+'/v1/models',{headers:{Authorization:'Bearer '+session}})
  if(!response.ok)throw Error(tx('cloudacct.could.not.load.the.model.list.e27878'))
  const data=await response.json() as {data:Model[]}
  const unique=[...new Map((data.data||[]).map(m=>[m.id.trim().toLowerCase(),m])).values()]
  setModels(unique)
  setSelected(previous=>unique.some(m=>m.id===previous)?previous:(unique[0]?.id||''))
 }
 useEffect(()=>{
  if(!showLoginOptions||desktopGoogleReady||!cloudUrl||!googleClientId||!button.current)return
  let active=true
  const initialize=()=>{
   if(!active||!button.current||!window.google)return
   button.current.replaceChildren()
   window.google.accounts.id.initialize({client_id:googleClientId,callback:async({credential})=>{
    setBusy(true);setMessage('')
    try{
     const response=await fetch(cloudUrl+'/v1/auth/google',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({credential})})
     if(!response.ok){
      const error=await response.json().catch(()=>({})) as {error?:string}
      throw Error(error.error||tx('cloudacct.google.account.authentication.failed.4cae3f'))
     }
     const data=await response.json() as {token:string}
     await completeLogin(data.token,'google')
    }catch(error){setMessage((error as Error).message)}finally{setBusy(false)}
   }})
   window.google.accounts.id.renderButton(button.current,{theme:'outline',size:'large',text:'signin_with',width:240})
  }
  if(window.google){initialize();return()=>{active=false}}
  const script=document.createElement('script')
  script.src='https://accounts.google.com/gsi/client'
  script.async=true
  script.onload=initialize
  script.onerror=()=>{if(active)setMessage(tx('cloudacct.could.not.load.the.google.sign.940c52'))}
  document.head.appendChild(script)
  return()=>{active=false;script.remove()}
 },[showLoginOptions,googleClientId,desktopGoogleReady,completeLogin])
 function logout(){
  clearSession();setIdentity(null);setBilling(null);setToken('');setModels([]);setSelected('');setModelSearch('');setMessage(tx('cloudacct.signed.out.of.dominion.cloud.6e8886'));
  void del('/api/cloud-link/session').catch(()=>{})
  window.google?.accounts.id.disableAutoSelect?.()
 }
 async function loadCatalog(){
  setCatalogBusy(true)
  try{
   const data=await get<{providers:CatalogProvider[];error?:string}>('/api/providers/catalog')
   setCatalog([...new Map((data.providers||[]).map(p=>[p.id.toLowerCase(),p])).values()])
   setCatalogMessage(data.error||tx('cloudacct.loaded.v0.providers.f970f4',{v0:(data.providers||[]).length}))
  }catch(e){setCatalogMessage((e as Error).message)}finally{setCatalogBusy(false)}
 }
 useEffect(()=>{if(managementTab==='providers'&&!catalog.length)void loadCatalog()},[managementTab])
 useEffect(()=>{
  if(!initialProviderId||managementTab!=='providers'||!catalog.length||initialCatalogApplied.current===initialProviderId)return
  const ordered=[...catalog].sort((a,b)=>a.name.localeCompare(b.name))
  const index=ordered.findIndex(p=>p.id===initialProviderId)
  if(index<0)return
  initialCatalogApplied.current=initialProviderId
  setCatalogSearch('');setProviderSort('name');setProviderMinModels(false)
  setProviderPage(Math.floor(index/40))
  setCatalogId(initialProviderId);setCatalogModel('');setCatalogModels([])
  setCatalogModelSearch('');setCatalogKey('');setRegistered(null)
  void loadCatalogModels(initialProviderId)
 },[initialProviderId,managementTab,catalog])
 async function loadCatalogModels(providerId=catalogId){
  const request=++catalogBrowseSeq.current
  if(!providerId)return
  setCatalogBusy(true);setCatalogMessage(tx('cloudacct.loading.the.public.model.list.966f10'))
  try{
   const response=await get<{models:RemoteModel[];cached?:boolean;error?:string}>('/api/providers/catalog/'+encodeURIComponent(providerId)+'/models')
   if(request!==catalogBrowseSeq.current)return
   const found=response.models||[]
   setCatalogModels(found)
   setCatalogModel(found[0]?.id||'')
   setCatalogMessage(response.error||(tx('cloudacct.found.v0.models.public.list.no.e4309c',{v0:found.length})))
  }catch(e){if(request===catalogBrowseSeq.current)setCatalogMessage((e as Error).message)}
  finally{if(request===catalogBrowseSeq.current)setCatalogBusy(false)}
 }
 async function ensureCatalogCredential(entry:CatalogProvider){
  const providers=await get<Array<{id:string;baseUrl:string;model?:string;hasKey?:boolean}>>('/api/providers')
  const baseUrl=entry.api.replace(/\/$/,'')
  const linked=providers.find(p=>p.hasKey&&p.baseUrl.replace(/\/$/,'')===baseUrl)
  const key=catalogKey.trim()
  if(!key&&!linked)throw Error(tx('cloudacct.you.can.browse.the.model.list.3e1c84'))
  return {providers,linked,key,baseUrl}
 }
 async function saveCatalogModel(){
  const entry=catalog.find(p=>p.id===catalogId)
  if(!entry||!catalogModel)return
  setCatalogBusy(true)
  try{
   const {providers,linked,key,baseUrl}=await ensureCatalogCredential(entry)
   const duplicate=providers.find(p=>p.baseUrl.replace(/\/$/,'')===baseUrl&&p.model===catalogModel&&p.hasKey)
   if(duplicate){
    setRegistered({providerId:duplicate.id,model:catalogModel,source:'catalog'})
    setCatalogMessage(tx('cloudacct.this.model.is.already.connected.to.406b42'));return
   }
   const blank=!key?providers.find(p=>p.baseUrl.replace(/\/$/,'')===baseUrl&&!p.model&&p.hasKey):undefined
   const saved=await post<{id:string}>('/api/providers',{id:blank?.id,name:entry.name+' · '+catalogModel,baseUrl,kind:catalogProviderKind(entry),apiKey:key||undefined,credentialSourceId:key?undefined:linked?.id,model:catalogModel,enabled:true,local:false,toolMode:'auto'})
   
   setRegistered({providerId:saved.id,model:catalogModel,source:'catalog'})
   await onProviderAdded()
   setCatalogMessage(tx('cloudacct.the.model.was.registered.for.chat.e86b73'))
  }catch(e){setCatalogMessage((e as Error).message)}finally{setCatalogBusy(false)}
 }
 async function importCatalogModels(){
  const entry=catalog.find(p=>p.id===catalogId)
  if(!entry||!catalogModels.length)return
  setCatalogBusy(true);setCatalogMessage(tx('cloudacct.registering.models.in.bulk.12b9b5'))
  try{
   const {providers,linked,key,baseUrl}=await ensureCatalogCredential(entry)
   const known=new Set(providers.filter(p=>p.baseUrl.replace(/\/$/,'')===baseUrl&&p.hasKey).map(p=>p.model))
   const blank=providers.find(p=>p.baseUrl.replace(/\/$/,'')===baseUrl&&!p.model&&p.hasKey)
   let added=0
   for(const model of catalogModels){
    if(!model.id||known.has(model.id))continue
    await post('/api/providers',{id:blank&&added===0?blank.id:undefined,name:entry.name+' · '+model.id,baseUrl,kind:catalogProviderKind(entry),apiKey:key||undefined,credentialSourceId:key?undefined:linked?.id,model:model.id,enabled:true,local:false,toolMode:'auto'})
    known.add(model.id);added++
   }
   await onProviderAdded()
   setCatalogMessage(tx('cloudacct.registered.v1.new.of.v0.total.7c5edb',{v0:catalogModels.length,v1:added}))
  }catch(e){setCatalogMessage((e as Error).message)}finally{setCatalogBusy(false)}
 }
 async function getOpenRouterFreeModels(){
  const response=await get<{models:RemoteModel[];cached?:boolean;error?:string}>('/api/providers/openrouter/free-models')
  if(response.error&&!response.models?.length)throw Error(response.error)
  const models=response.models||[]
  setRouterModels(models)
  return {models,message:response.error}
 }
 async function browseOpenRouterFree(){
  setRouterBusy(true);setRouterMessage(tx('cloudacct.loading.public.free.models.283bd6'))
  try{
   const {models,message}=await getOpenRouterFreeModels()
   setRouterMessage(message||(tx('cloudacct.found.v0.free.openrouter.text.models.2b6bf3',{v0:models.length})))
  }catch(error){setRouterMessage((error as Error).message)}finally{setRouterBusy(false)}
 }
 async function ensureOpenRouterCredential(){
  const baseUrl='https://openrouter.ai/api/v1'
  const existing=await get<Array<{id:string;baseUrl:string;model?:string;hasKey?:boolean}>>('/api/providers')
  const linked=existing.find(p=>p.hasKey&&p.baseUrl.replace(/\/$/,'')===baseUrl)
  const key=routerKey.trim()
  if(!key&&!linked)throw Error(tx('cloudacct.public.free.models.can.be.browsed.5c2fa0'))
  return {baseUrl,existing,linked,key}
 }
 async function saveOpenRouterModel(){
  const selectedModel=routerModels.find(model=>model.id===routerSelected)
  if(!selectedModel)return
  setRouterBusy(true);setRouterMessage('')
  try{
   const {baseUrl,existing,linked,key}=await ensureOpenRouterCredential()
   const duplicate=existing.find(p=>p.baseUrl.replace(/\/$/,'')===baseUrl&&p.model===selectedModel.id&&p.hasKey)
   if(duplicate){
    setRegistered({providerId:duplicate.id,model:selectedModel.id,source:'openrouter'})
    setRouterMessage(tx('cloudacct.this.model.is.already.connected.you.9936de'))
    return
   }
   const saved=await post<{id:string}>('/api/providers',{name:tx('cloudacct.openrouter.free.v0.1441a8',{v0:selectedModel.name||selectedModel.id}),baseUrl,kind:'openai',apiKey:key||undefined,credentialSourceId:key?undefined:linked?.id,model:selectedModel.id,enabled:true,local:false,toolMode:'auto'})
   setRegistered({providerId:saved.id,model:selectedModel.id,source:'openrouter'})
   await onProviderAdded()
   setRouterMessage(tx('cloudacct.the.selected.free.model.was.registered.027cab'))
  }catch(error){setRouterMessage((error as Error).message)}finally{setRouterBusy(false)}
 }
 async function importOpenRouterFree(){
  setRouterBusy(true);setRouterMessage(tx('cloudacct.registering.free.models.b697b2'))
  try{
   const {baseUrl,existing,linked,key}=await ensureOpenRouterCredential()
   const free=routerModels.length?routerModels:(await getOpenRouterFreeModels()).models
   const known=new Set(existing.filter(p=>p.baseUrl.replace(/\/$/,'')===baseUrl&&p.hasKey).map(p=>p.model))
   let added=0
   for(const model of free){
    if(!model.id||known.has(model.id))continue
    await post('/api/providers',{name:tx('cloudacct.openrouter.free.v0.1441a8',{v0:model.name||model.id}),baseUrl,kind:'openai',apiKey:key||undefined,credentialSourceId:key?undefined:linked?.id,model:model.id,enabled:true,local:false,toolMode:'auto'})
    known.add(model.id);added++
   }
   await onProviderAdded()
   setRouterMessage(tx('cloudacct.checked.v0.free.models.registered.v1.fb3b12',{v0:free.length,v1:added}))
  }catch(error){setRouterMessage((error as Error).message)}finally{setRouterBusy(false)}
 }
 async function register(){
  if(!token||!selected)return
  setBusy(true);setMessage('')
  // The relay publishes a readable name next to the routing id; keep the id
  // for requests and use the name only for what the owner sees.
  const label=models.find(model=>model.id===selected)?.name||selected
  try{
   const existing=await get<Array<{id:string;baseUrl:string;model:string}>>('/api/providers')
   const match=existing.find(p=>p.baseUrl.replace(/\/$/,'')===cloudUrl+'/v1'&&p.model===selected)
   if(match){
    await post('/api/providers',{id:match.id,name:'DOMINION Cloud · '+label,baseUrl:cloudUrl+'/v1',kind:'openai',apiKey:token,model:selected,enabled:true,local:false,toolMode:'compat'})
    setRegistered({providerId:match.id,model:selected,source:'cloud'})
    await onProviderAdded()
    setMessage(tx('cloudacct.refreshed.the.existing.model.s.sign.fb2369'))
    return
   }
   const saved=await post<{id:string}>('/api/providers',{name:'DOMINION Cloud · '+label,baseUrl:cloudUrl+'/v1',kind:'openai',apiKey:token,model:selected,enabled:true,local:false,toolMode:'compat'})
   setRegistered({providerId:saved.id,model:selected,source:'cloud'})
   await onProviderAdded()
   setMessage(tx('cloudacct.the.model.was.registered.select.it.7ff240'))
  }catch(error){setMessage((error as Error).message)}finally{setBusy(false)}
 }
 const filteredCatalog=catalog.filter(p=>(p.name+' '+p.id).toLowerCase().includes(catalogSearch.toLowerCase())&&(!providerMinModels||p.models>0)).sort((a,b)=>providerSort==='models'?b.models-a.models||a.name.localeCompare(b.name):a.name.localeCompare(b.name))
 const providerPageCount=Math.max(1,Math.ceil(filteredCatalog.length/40))
 const visibleCatalog=filteredCatalog.slice(providerPage*40,(providerPage+1)*40)
 const filteredModels=catalogModels.filter(model=>(model.id+' '+(model.name||'')).toLowerCase().includes(catalogModelSearch.toLowerCase()))
 const visibleModels=filteredModels.slice(0,100)
 const filteredRouterModels=routerModels.filter(model=>(model.id+' '+(model.name||'')).toLowerCase().includes(routerSearch.toLowerCase()))
 const goToRegisteredChat=()=>{if(registered)window.location.hash='#/chat?'+new URLSearchParams({provider:registered.providerId,model:registered.model})}
 return <section className="rounded-xl border border-divider bg-surface p-4">
  {managementTab==='cloud'&&<><strong className="text-ui-sm">{token?tx('cloudacct.dominion.cloud.my.account.2a84bc'):tx('cloudacct.dominion.cloud.easy.sign.in.ce0d0c')}</strong>
  <p className="mt-1 text-ui-xs text-muted">{token?tx('cloudacct.you.are.signed.in.manage.cloud.8ba90d'):tx('cloudacct.without.signing.in.you.can.still.9ae5fa')}</p>
  {!token&&cloudUrl&&<div className="mt-3">
   <button type="button" onClick={()=>setShowLoginOptions(true)} className="rounded-lg bg-brand px-4 py-2 text-ui-xs font-semibold text-white">{tx('cloudacct.sign.up.sign.in.c9f21c')}</button>
   {showLoginOptions&&<div role="dialog" aria-modal="true" aria-label={tx('cloudacct.dominion.sign.up.and.sign.in.69981c')} className="fixed inset-0 z-[100] flex items-center justify-center bg-black/50 p-4" onClick={()=>setShowLoginOptions(false)}>
    <div className="w-full max-w-sm rounded-xl bg-white p-5 shadow-xl" onClick={event=>event.stopPropagation()}>
     <div className="flex items-center justify-between gap-3"><strong className="text-base">{tx('cloudacct.dominion.sign.up.sign.in.9c76a0')}</strong><button type="button" onClick={()=>setShowLoginOptions(false)} aria-label={tx('cloudacct.close.94b7db')} className="rounded-lg border px-3 py-1">{tx('cloudacct.close.94b7db')}</button></div>
     <p className="my-3 text-ui-xs text-muted">{tx('cloudacct.your.first.authentication.creates.your.account.718ecf')}</p>
     <div className="flex flex-col items-start gap-3">
      {desktopGoogleReady?
       <button type="button" onClick={()=>void startNativeGoogle()} disabled={busy||Boolean(nativeFlow)} className="w-full rounded-lg border border-divider bg-white px-4 py-3 text-ui-sm font-semibold text-ink disabled:opacity-60">
        {nativeFlow?tx('cloudacct.waiting.for.google.authentication.to.complete.7c2d8e'):tx('cloudacct.continue.with.google.ffa5ee')}
       </button>
       :googleClientId?<div ref={button} aria-label={tx('cloudacct.continue.with.your.google.account.e1119a')}/>:null}
      <p className="text-ui-tiny text-muted">{tx('cloudacct.sign.up.and.sign.in.with.f461a5')}</p>
      {emailReady&&<CloudEmailLogin cloudUrl={cloudUrl} onSuccess={emailLoginComplete}/>}
      {message&&<p role="status" className="text-ui-xs text-brand-hover">{message}</p>}
     </div>
    </div>
   </div>}
  </div>}
  {!cloudUrl&&<p className="mt-2 text-ui-xs text-muted">{tx('cloudacct.the.dominion.cloud.server.address.is.6bcdb4')}</p>}
  {token&&<div className="mt-3 flex flex-wrap items-center gap-2">
   <input aria-label={tx('cloudacct.search.models.3efaaf')} value={modelSearch} onChange={e=>setModelSearch(e.target.value)} placeholder={tx('cloudacct.search.by.model.name.or.provider.0f1788')} className="min-w-0 flex-1 rounded-lg border px-3 py-2 text-ui-xs"/>
   <select aria-label={tx('cloudacct.model.pricing.filter.995a98')} value={modelFilter} onChange={e=>setModelFilter(e.target.value as 'all'|'free'|'paid')} className="rounded-lg border px-3 py-2 text-ui-xs">
    <option value="all">{tx('cloudacct.all.934dd2')}</option><option value="free">{tx('cloudacct.free.9caae3')}</option><option value="paid">{tx('cloudacct.paid.4b1c98')}</option>
   </select>
   <select aria-label={tx('cloudacct.dominion.model.f9e41e')} value={models.some(model=>model.id===selected&&(modelFilter==='all'||(modelFilter==='free'?model.free:!model.free))&&(model.id+' '+(model.name||'')+' '+(model.provider||'')).toLowerCase().includes(modelSearch.toLowerCase()))?selected:''} onChange={e=>setSelected(e.target.value)} className="min-w-0 flex-1 rounded-lg border px-3 py-2 text-ui-xs">
    <option value="" disabled>{tx('cloudacct.select.a.model.47d8bc')}</option>
    {models.filter(model=>(modelFilter==='all'||(modelFilter==='free'?model.free:!model.free))&&(model.id+' '+(model.name||'')+' '+(model.provider||'')).toLowerCase().includes(modelSearch.toLowerCase())).map(model=><option key={model.id} value={model.id}>{model.name||model.id} · {model.free?tx('cloudacct.free.9caae3'):tx('cloudacct.paid.4b1c98')}{model.provider?' · '+model.provider:''}</option>)}
   </select>
   <button type="button" disabled={busy||!selected||!models.some(model=>model.id===selected&&(modelFilter==='all'||(modelFilter==='free'?model.free:!model.free))&&(model.id+' '+(model.name||'')+' '+(model.provider||'')).toLowerCase().includes(modelSearch.toLowerCase()))} onClick={()=>void register()} className="rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white disabled:opacity-50">{tx('cloudacct.register.model.35a203')}</button>
  </div>}
  {token&&<div className="mt-3 rounded-xl border border-divider bg-white p-3 text-ui-xs">
   <div className="flex flex-wrap items-center justify-between gap-2"><span>{tx('cloudacct.my.subscription.607104')}<strong>{billing?.plan==='pro'?'Pro':tx('cloudacct.free.9caae3')}</strong>{billing?.valid_until&&billing.plan==='pro'?tx('cloudacct.expires.v0.8f4def',{v0:new Date(billing.valid_until*1000).toLocaleDateString('ko-KR')}):''}</span>
    <button type="button" className="rounded-lg border px-3 py-2" onClick={()=>setShowCheckout(true)}>{tx('cloudacct.plans.payment.817669')}</button></div>
   <div className="mt-2 flex flex-wrap items-center gap-2"><span className="text-muted">{tx('cloudacct.identity.verification.for.paid.use.0813cb')}{identity?.verified?tx('cloudacct.done.8d8680'):tx('cloudacct.not.done.1c20b3')}</span>{!identity?.verified&&<button type="button" disabled={identityBusy} onClick={()=>void verifyIdentity()} className="rounded-lg border px-3 py-2">{identityBusy?tx('cloudacct.verifying.764451'):tx('cloudacct.pass.easy.identity.verification.ba75f6')}</button>}</div>
   {billingMessage&&<p role="status" className="mt-2">{billingMessage}</p>}
  </div>}
  {token&&billing&&<p className="mt-2 text-ui-xs text-muted" role="status">{tx('cloudacct.dominion.free.ai.v0.v1.used.3b6c19',{v0:billing.free_daily_used ?? 0,v1:billing.free_daily_limit ?? 20,v2:billing.free_daily_remaining ?? 0})}</p>}
  {token&&showCheckout&&<div role="dialog" aria-modal="true" aria-label={tx('cloudacct.dominion.subscription.payment.2665af')} className="mt-3 rounded-xl border border-divider bg-white p-4">
   <div className="flex items-center justify-between"><strong>{tx('cloudacct.dominion.pro.subscription.payment.9ff0a0')}</strong><button type="button" onClick={()=>setShowCheckout(false)}>{tx('cloudacct.close.94b7db')}</button></div>
   <p className="mt-2 text-ui-xs">{tx('cloudacct.the.free.plan.remains.available.pro.75f920')}</p>
   <p className="mt-2 text-ui-base font-semibold">{tx('cloudacct.v0.krw.30.days.c35657',{v0:billing?.pro_price_krw?.toLocaleString('ko-KR')||tx('cloudacct.price.not.set.9109c7')})}</p>
   {billing?.checkout_enabled
    ?<button type="button" disabled={billingBusy} onClick={()=>void startCheckout()} className="mt-3 rounded-lg bg-brand px-4 py-2 text-white disabled:opacity-50">{billingBusy?tx('cloudacct.opening.the.payment.window.2784a8'):tx('cloudacct.pay.with.toss.payments.211e13')}</button>
    :<p className="mt-2 text-ui-xs text-muted">{tx('cloudacct.payments.are.not.open.yet.you.33d696')}</p>}
  </div>}
  {registered?.source==='cloud'&&<button type="button" onClick={goToRegisteredChat} className="mt-2 rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white">{tx('cloudacct.chat.with.the.registered.model.a00b6a')}</button>}
  {token&&<CloudLinkPanel token={token}/>}
  {token&&<CloudAppConnections key={token} cloudUrl={cloudUrl} token={token}/>}
  {token&&<button type="button" className="mt-3 rounded-lg border px-3 py-2 text-ui-xs" onClick={logout}>{tx('cloudacct.sign.out.3879f0')}</button>}
  </>}
  {managementTab==='providers'&&<div className="mt-4 border-t border-divider pt-4">

   <div className="mt-3"><strong className="text-ui-sm">{tx('cloudacct.connect.ai.providers.f8ab40')}</strong>
   <p className="mt-1 text-ui-xs text-muted">{tx('cloudacct.pick.a.provider.to.see.its.281585')}</p>
   <div className="mt-2 flex flex-wrap gap-2">
    <button type="button" disabled={catalogBusy} onClick={()=>void loadCatalog()} className="rounded-lg border px-3 py-2 text-ui-xs">{tx('cloudacct.load.provider.list.1faab9')}</button>
    <input aria-label={tx('cloudacct.search.ai.providers.aa96ec')} value={catalogSearch} onChange={e=>{setCatalogSearch(e.target.value);setProviderPage(0)}} placeholder={tx('cloudacct.search.by.provider.name.1ac781')} className="min-w-0 flex-1 rounded-lg border px-3 py-2 text-ui-xs"/>
   </div>
   {catalog.length>0&&<div className="mt-2 flex flex-wrap items-center gap-2 text-ui-xs">
    <span className="text-muted">{tx('cloudacct.v0.v1.providers.e705ef',{v0:filteredCatalog.length,v1:catalog.length})}</span>
    <label className="flex items-center gap-1"><input type="checkbox" checked={providerMinModels} onChange={e=>{setProviderMinModels(e.target.checked);setProviderPage(0)}}/>{tx('cloudacct.only.providers.with.models.dedd90')}</label>
   </div>}
   {catalog.length>0&&<div className="mt-2 flex flex-wrap gap-2"><select aria-label={tx('cloudacct.sort.providers.0fa992')} value={providerSort} onChange={e=>{setProviderSort(e.target.value as 'name'|'models');setProviderPage(0)}} className="rounded-lg border px-3 py-2 text-ui-xs"><option value="name">{tx('cloudacct.by.name.a6a2e3')}</option><option value="models">{tx('cloudacct.most.models.first.d796cb')}</option></select>
    <select aria-label={tx('cloudacct.select.an.ai.provider.0607b9')} value={catalogId} onChange={e=>{const id=e.target.value;setRegistered(null);setCatalogId(id);setCatalogModels([]);setCatalogModel('');setCatalogModelSearch('');setCatalogKey('');setCatalogMessage('');void loadCatalogModels(id)}} className="min-w-0 flex-1 rounded-lg border px-3 py-2 text-ui-xs">
     <option value="">{tx('cloudacct.select.a.provider.ec44eb')}</option>
     {visibleCatalog.map(p=><option key={p.id} value={p.id}>{p.name} ({p.models})</option>)}
    </select>
    <div className="flex items-center gap-2 text-ui-xs"><button type="button" className="rounded border px-2 py-1" disabled={providerPage===0} onClick={()=>{catalogBrowseSeq.current++;setCatalogBusy(false);setProviderPage(p=>Math.max(0,p-1));setCatalogId('');setCatalogModels([]);setCatalogKey('');setCatalogModel('');}}>{tx('cloudacct.previous.dc0345')}</button><span>{providerPage+1} / {providerPageCount}</span><button type="button" className="rounded border px-2 py-1" disabled={providerPage+1>=providerPageCount} onClick={()=>{catalogBrowseSeq.current++;setCatalogBusy(false);setProviderPage(p=>p+1);setCatalogId('');setCatalogModels([]);setCatalogKey('');setCatalogModel('');}}>{tx('cloudacct.next.854c76')}</button></div>
    <button type="button" disabled={catalogBusy||!catalogId} onClick={()=>void loadCatalogModels()} className="rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white disabled:opacity-50">{catalogBusy?tx('cloudacct.loading.92c14e'):tx('cloudacct.browse.models.no.key.needed.393926')}</button>
   </div>}
   {catalogModels.length>0&&<div className="mt-3 rounded-xl border border-divider bg-white p-3">
    <div className="flex flex-wrap items-center justify-between gap-2 text-ui-xs"><strong>{tx('cloudacct.public.model.list.v0.v1.069190',{v0:filteredModels.length,v1:catalogModels.length})}</strong><span className="text-muted">{tx('cloudacct.searchable.without.an.api.key.90bf99')}</span></div>
    <input aria-label={tx('cloudacct.search.provider.models.66f301')} value={catalogModelSearch} onChange={e=>setCatalogModelSearch(e.target.value)} placeholder={tx('cloudacct.search.by.model.name.bd6ae6')} className="mt-2 w-full rounded-lg border px-3 py-2 text-ui-xs"/>
    {visibleModels.length>0?<select aria-label={tx('cloudacct.select.a.public.provider.model.b08625')} value={visibleModels.some(m=>m.id===catalogModel)?catalogModel:''} onChange={e=>setCatalogModel(e.target.value)} className="mt-2 w-full rounded-lg border px-3 py-2 text-ui-xs">
     <option value="">{tx('cloudacct.select.a.model.47d8bc')}</option>
     {visibleModels.map(m=><option key={m.id} value={m.id}>{m.name||m.id} · {m.id}</option>)}
    </select>:<p className="mt-2 text-ui-tiny text-muted">{tx('cloudacct.no.models.found.a041cc')}</p>}
    {filteredModels.length>100&&<p className="mt-1 text-ui-tiny text-muted">{tx('cloudacct.showing.the.first.100.only.narrow.1ccafc')}</p>}
    {catalogModels.find(m=>m.id===catalogModel)&&<p className="mt-2 break-all text-ui-tiny leading-5 text-ink-muted">{tx('cloudacct.model.name.v0.ea8fb2',{v0:catalogModel})}{catalogModels.find(m=>m.id===catalogModel)?.context?tx('cloudacct.context.v0.tokens.82b1bd',{v0:catalogModels.find(m=>m.id===catalogModel)?.context?.toLocaleString()??''}):''}{catalogModels.find(m=>m.id===catalogModel)?.reasoning===true?tx('cloudacct.reasoning.supported.fa43ad'):''}{catalogModels.find(m=>m.id===catalogModel)?.toolCall===true?tx('cloudacct.tool.calling.supported.ebbc32'):''}</p>}
    <div className="mt-3 flex flex-wrap gap-2 border-t border-divider-soft pt-3">
     <input type="password" autoComplete="off" aria-label={tx('cloudacct.provider.api.key.only.needed.to.17cbeb')} value={catalogKey} onChange={e=>setCatalogKey(e.target.value)} placeholder={tx('cloudacct.api.key.for.chat.registration.not.87a389')} className="min-w-0 flex-1 rounded-lg border px-3 py-2 text-ui-xs"/>
     <button type="button" disabled={catalogBusy||!visibleModels.some(m=>m.id===catalogModel)} onClick={()=>void saveCatalogModel()} className="rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white disabled:opacity-50">{tx('cloudacct.register.selected.model.for.chat.b21490')}</button>
     <button type="button" disabled={catalogBusy} onClick={()=>void importCatalogModels()} className="rounded-lg border px-3 py-2 text-ui-xs disabled:opacity-50">{tx('cloudacct.register.all.8cd3b3')}</button>
    </div>
    <p className="mt-2 text-ui-tiny text-muted">{tx('cloudacct.browsing.the.list.is.free.actually.696b19')}</p>
   </div>}
   {catalog.length>0&&<p className="mt-2 text-ui-xs text-muted">{tx('cloudacct.v0.results.v1.providers.total.duplicates.76150e',{v0:filteredCatalog.length,v1:catalog.length})}</p>}
   <p className="mt-2 text-ui-xs text-muted">{tx('cloudacct.you.can.browse.the.list.without.c09554')}</p>
   {catalogMessage&&<p role="status" className="mt-2 text-ui-xs text-muted">{catalogMessage}</p>}
   {registered?.source==='catalog'&&<button type="button" onClick={goToRegisteredChat} className="mt-2 rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white">{tx('cloudacct.chat.with.the.registered.model.a00b6a')}</button>}
   </div>
  </div>}
  {managementTab==='providers'&&<div className="mt-4 border-t border-divider pt-4">
   <strong className="text-ui-sm">{tx('cloudacct.bulk.register.free.openrouter.models.073383')}</strong>
   <p className="mt-1 text-ui-xs text-muted">{tx('cloudacct.searching.public.free.model.names.and.506234')}</p>
   <div className="mt-2 flex flex-wrap gap-2">
    <button type="button" disabled={routerBusy} onClick={()=>void browseOpenRouterFree()} className="rounded-lg border px-3 py-2 text-ui-xs disabled:opacity-50">{routerBusy?tx('cloudacct.loading.92c14e'):tx('cloudacct.browse.free.models.no.key.needed.daa5c4')}</button>
    <input aria-label={tx('cloudacct.search.free.openrouter.models.a5eeec')} value={routerSearch} onChange={e=>setRouterSearch(e.target.value)} placeholder={tx('cloudacct.search.by.free.model.name.a3bdb1')} className="min-w-0 flex-1 rounded-lg border px-3 py-2 text-ui-xs"/>
   </div>
   {routerModels.length>0&&<div className="mt-2 max-h-48 overflow-y-auto rounded-lg border bg-white px-3 py-2 text-ui-tiny text-ink-muted">
    <strong>{tx('cloudacct.public.free.models.v0.v1.be27c7',{v0:filteredRouterModels.length,v1:routerModels.length})}</strong>
    {filteredRouterModels.slice(0,60).map(m=><button type="button" key={m.id} aria-pressed={routerSelected===m.id} onClick={()=>{setRouterSelected(m.id);setRegistered(null)}} className={'block w-full border-b border-divider-soft px-1 py-1.5 text-left hover:bg-surface-soft '+(routerSelected===m.id?'bg-brand-subtle':'')}><span className="font-semibold">{m.name||m.id}</span><span className="ml-2 break-all text-muted">{m.id}</span>{m.context?tx('cloudacct.v0.tokens.ef009e',{v0:m.context.toLocaleString()}):''}</button>)}
    {filteredRouterModels.length>60&&<p className="mt-2 text-muted">{tx('cloudacct.showing.the.first.60.only.narrow.516c1f')}</p>}
   </div>}
   <div className="mt-2 flex flex-wrap gap-2">
    <input type="password" autoComplete="off" aria-label={tx('cloudacct.openrouter.api.key.only.needed.to.1df001')} value={routerKey} onChange={e=>setRouterKey(e.target.value)} placeholder={tx('cloudacct.api.key.for.chat.registration.da132a')} className="min-w-0 flex-1 rounded-lg border px-3 py-2 text-ui-xs"/>
    <button type="button" disabled={routerBusy||!routerSelected} onClick={()=>void saveOpenRouterModel()} className="rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white disabled:opacity-50">{routerBusy?tx('cloudacct.registering.caf39c'):tx('cloudacct.register.selected.model.49bc58')}</button>
    <button type="button" disabled={routerBusy||!routerModels.length} onClick={()=>void importOpenRouterFree()} className="rounded-lg border px-3 py-2 text-ui-xs disabled:opacity-50">{tx('cloudacct.register.all.8cd3b3')}</button>
   </div>
   {routerMessage&&<p role="status" className="mt-2 text-ui-xs text-muted">{routerMessage}</p>}
   {registered?.source==='openrouter'&&<button type="button" onClick={goToRegisteredChat} className="mt-2 rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white">{tx('cloudacct.chat.with.the.registered.model.a00b6a')}</button>}
  </div>}
 </section>
}
