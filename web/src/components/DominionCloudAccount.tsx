import {useCallback,useEffect,useRef,useState} from 'react'
import {CloudEmailLogin} from './CloudEmailLogin'
import {CloudAppConnections} from './CloudAppConnections'
import {CloudLinkPanel} from './CloudLinkPanel'
import {decodeNativeGoogleFlight,encodeNativeGoogleFlight} from '../utils/cloudAuthFlight'
import {del,get,post} from '../api'

type GoogleResponse={credential:string}
type IdentityStatus={verified:boolean;verified_at:number|null;provider:string|null}
type PortOneSdk={requestIdentityVerification:(options:Record<string,unknown>)=>Promise<{code?:string;message?:string}>}
declare global {interface Window {PortOne?:PortOneSdk}}
type Billing={plan:string;valid_until:number|null;pro_price_krw:number|null;checkout_enabled:boolean;toss_client_key:string|null;free_daily_limit:number;free_daily_used:number;free_daily_remaining:number;free_quota_reset_utc:string}
type TossPayment={requestPayment:(args:{method:string;amount:{currency:string;value:number};orderId:string;orderName:string;successUrl:string;failUrl:string})=>Promise<void>}
declare global {interface Window {TossPayments?:(key:string)=>{payment:(args:{customerKey:string})=>TossPayment}}}
type GoogleIdentity={accounts:{id:{initialize:(config:{client_id:string;callback:(response:GoogleResponse)=>void})=>void;renderButton:(element:HTMLElement,options:Record<string,unknown>)=>void;disableAutoSelect?:()=>void}}}
declare global {interface Window {google?:GoogleIdentity}}
type Model={id:string;name?:string;free:boolean;provider?:string;input_micro_krw?:number;output_micro_krw?:number;context?:number;context_length?:number;context_window?:number;max_model_len?:number;n_ctx?:number;limit?:{context?:number;input?:number}}
type CatalogProvider={id:string;name:string;api:string;models:number;doc?:string}
type RemoteModel={id:string;name?:string;context?:number|null;reasoning?:boolean|null;toolCall?:boolean|null}
const catalogProviderKind=(provider:CatalogProvider):'anthropic'|'openai'=>/anthropic/i.test(provider.id+' '+provider.api)?'anthropic':'openai'
const cloudUrl=(import.meta.env.VITE_DOMINION_CLOUD_URL||'').replace(/\/$/,'')
// Device models may publish the context window the other machine honors.
// Register it as the provider's initial limit; the owner can edit it later.
function publishedModelContext(model?:Model){
 const value=model?.context??model?.context_length??model?.context_window??model?.max_model_len??model?.n_ctx??model?.limit?.context??model?.limit?.input
 return typeof value==='number'&&Number.isFinite(value)&&value>=1024?Math.round(value):undefined
}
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
export function DominionCloudAccount({onProviderAdded,initialTab='cloud',initialProviderId,hideManagementNavigation=false}:{onProviderAdded:()=>Promise<unknown>;initialTab?:'cloud'|'providers';initialProviderId?:string;hideManagementNavigation?:boolean}) {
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
 const [managementTab,setManagementTab]=useState<'cloud'|'providers'>(initialTab)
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
 const [catalogProviderId,setCatalogProviderId]=useState('')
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
  setMessage((method==='google'?'Google 계정으로 로그인했습니다.':'이메일 확인으로 로그인했습니다.')
   +(rotated?' 기존 Cloud 모델 '+rotated+'개의 세션 토큰도 갱신했습니다.':''))
  try{await Promise.all([fetchModels(session),loadBilling(session)])}
  catch(error){setMessage('로그인은 완료됐지만 Cloud 정보 조회에 실패했습니다: '+(error as Error).message)}
 },[])
 const emailLoginComplete=useCallback(async(session:string)=>completeLogin(session,'email'),[completeLogin])
 useEffect(()=>{
  if(!cloudUrl)return
  const controller=new AbortController()
  void fetch(cloudUrl+'/v1/public-config',{signal:controller.signal})
   .then(async response=>{
    const data=await response.json().catch(()=>({})) as {google_client_id?:string|null;google_desktop_client_id?:string|null;providers?:{email?:boolean};error?:string}
    if(!response.ok)throw Error(data.error||'로그인 서버에 연결하지 못했습니다.')
    if(!controller.signal.aborted){
     if(typeof data.google_client_id==='string')setGoogleClientId(data.google_client_id)
     if(typeof data.google_desktop_client_id==='string')setDesktopClientId(data.google_desktop_client_id)
     setEmailReady(Boolean(data.providers?.email))
     if(!data.google_client_id&&!data.google_desktop_client_id&&!data.providers?.email)setMessage('로그인 제공자 설정이 아직 완료되지 않았습니다.')
    }
   })
   .catch(error=>{if(!controller.signal.aborted)setMessage('Google 로그인 설정 조회 실패: '+(error as Error).message)})
  return()=>controller.abort()
 },[])
 const desktopGoogleReady=Boolean(desktopClientId&&['127.0.0.1','localhost'].includes(window.location.hostname))
 async function startNativeGoogle(){
  if(!desktopGoogleReady||nativeFlow||busy)return
  setBusy(true);setMessage('')
  try{
   const started=await post<{id:string;status:string}>('/api/cloud-auth/google/start',{})
   if(!started.id||started.status!=='waiting')throw Error('Google 브라우저 인증을 시작하지 못했습니다.')
   sessionStorage.setItem('dominion_cloud_google_native_flight',encodeNativeGoogleFlight(started.id))
   setNativeFlow(started.id)
   setMessage('브라우저에서 Google 계정을 선택하세요. 인증 후 DOMINION으로 돌아옵니다.')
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
    if(response.status!=='done'||!response.token)throw Error(response.error||'Google 인증을 완료하지 못했습니다.')
    await completeLogin(response.token,'google')
    sessionStorage.removeItem('dominion_cloud_google_native_flight')
    setNativeFlow('')
    void post('/api/cloud-auth/google/ack',{id:nativeFlow}).catch(()=>{})
    return
   }
   if(active)throw Error('Google 인증 시간이 만료됐습니다. 다시 시도하세요.')
  }
  void run().catch(error=>{if(active){sessionStorage.removeItem('dominion_cloud_google_native_flight');setMessage((error as Error).message);setNativeFlow('')}})
  return()=>{active=false}
 },[nativeFlow,completeLogin])
 async function loadBilling(session:string){
  const response=await fetch(cloudUrl+'/v1/billing',{headers:{Authorization:'Bearer '+session}})
  if(!response.ok)throw Error('구독 정보를 불러오지 못했습니다.')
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
   if(!start.ok||!config.identityVerificationId||!config.storeId||!config.channelKey)throw Error(config.error||'본인확인 설정을 확인해 주세요.')
   if(!window.PortOne){
    const script=document.createElement('script');script.src='https://cdn.portone.io/v2/browser-sdk.js'
    await new Promise<void>((resolve,reject)=>{script.onload=()=>resolve();script.onerror=()=>reject(Error('본인확인 창을 불러오지 못했습니다.'));document.head.appendChild(script)})
   }
   if(!window.PortOne)throw Error('본인확인 SDK를 사용할 수 없습니다.')
   const result=await window.PortOne.requestIdentityVerification({storeId:config.storeId,channelKey:config.channelKey,identityVerificationId:config.identityVerificationId})
   if(result.code)throw Error(result.message||'본인확인이 취소되었거나 실패했습니다.')
   const confirm=await fetch(cloudUrl+'/v1/identity/confirm',{method:'POST',headers:{Authorization:'Bearer '+token,'content-type':'application/json'},body:JSON.stringify({identityVerificationId:config.identityVerificationId})})
   if(!confirm.ok)throw Error('본인확인 결과를 검증하지 못했습니다.')
   setIdentity({verified:true,verified_at:Math.floor(Date.now()/1000),provider:'portone'})
   setBillingMessage('본인확인이 완료됐습니다.')
  }catch(e){setBillingMessage((e as Error).message)}finally{setIdentityBusy(false)}
 }
 async function startCheckout(){
  if(!token||!billing?.checkout_enabled)return
  if(!identity?.verified){setBillingMessage('유료 결제 전에 본인확인을 완료해 주세요.');return}
  setBillingBusy(true);setBillingMessage('')
  try{
   const response=await fetch(cloudUrl+'/v1/billing/checkout',{method:'POST',headers:{Authorization:'Bearer '+token,'content-type':'application/json'},body:JSON.stringify({plan:'pro'})})
   if(!response.ok)throw Error('결제 주문 생성 실패')
   const order=await response.json() as {orderId:string;amount:number;orderName:string;customerKey:string;clientKey:string}
   if(!document.querySelector('script[data-dominion-toss]')){
    const script=document.createElement('script');script.src='https://js.tosspayments.com/v2/standard';script.dataset.dominionToss='1'
    await new Promise<void>((resolve,reject)=>{script.onload=()=>resolve();script.onerror=()=>reject(Error('결제 SDK 로딩 실패'));document.head.appendChild(script)})
   }
   const toss=(window as Window & {TossPayments?:(key:string)=>{payment:(options:{customerKey:string})=>{requestPayment:(options:Record<string,unknown>)=>Promise<void>}}}).TossPayments
   if(!toss)throw Error('결제 SDK를 사용할 수 없습니다.')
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
    if(!orderId||!paymentKey||!Number.isSafeInteger(amount)){setBillingMessage('결제 정보가 올바르지 않습니다.');return}
    void fetch(cloudUrl+'/v1/billing/confirm',{method:'POST',headers:{Authorization:'Bearer '+saved,'content-type':'application/json'},body:JSON.stringify({orderId,paymentKey,amount})})
     .then(async response=>{if(!response.ok)throw Error('결제 확인 중 오류가 발생했습니다. 주문번호: '+orderId);setBillingMessage('결제 확인 완료 · Pro 구독이 활성화됐습니다.');await loadBilling(saved)})
     .catch(e=>setBillingMessage((e as Error).message))
   }else setBillingMessage('결제가 취소되었거나 실패했습니다.')
  }
  void Promise.all([fetchModels(saved),loadBilling(saved)]).catch(()=>{clearSession();setToken('')})
 },[])
  async function fetchModels(session:string){
  const response=await fetch(cloudUrl+'/v1/models',{headers:{Authorization:'Bearer '+session}})
  if(!response.ok)throw Error('모델 목록을 가져오지 못했습니다.')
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
      throw Error(error.error||'Google 계정 인증에 실패했습니다.')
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
  script.onerror=()=>{if(active)setMessage('Google 로그인 창을 불러오지 못했습니다. 네트워크나 차단 설정을 확인해 주세요.')}
  document.head.appendChild(script)
  return()=>{active=false;script.remove()}
 },[showLoginOptions,googleClientId,desktopGoogleReady,completeLogin])
 function logout(){
  clearSession();setIdentity(null);setBilling(null);setToken('');setModels([]);setSelected('');setModelSearch('');setMessage('DOMINION Cloud에서 로그아웃했습니다.');
  void del('/api/cloud-link/session').catch(()=>{})
  window.google?.accounts.id.disableAutoSelect?.()
 }
 async function loadCatalog(){
  setCatalogBusy(true)
  try{
   const data=await get<{providers:CatalogProvider[];error?:string}>('/api/providers/catalog')
   setCatalog([...new Map((data.providers||[]).map(p=>[p.id.toLowerCase(),p])).values()])
   setCatalogMessage(data.error||'업체 '+(data.providers||[]).length+'개를 불러왔습니다.')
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
  setCatalogBusy(true);setCatalogMessage('공개 모델 목록 조회 중…')
  try{
   const response=await get<{models:RemoteModel[];cached?:boolean;error?:string}>('/api/providers/catalog/'+encodeURIComponent(providerId)+'/models')
   if(request!==catalogBrowseSeq.current)return
   const found=response.models||[]
   setCatalogModels(found)
   setCatalogModel(found[0]?.id||'')
   setCatalogMessage(response.error||(found.length+'개 모델 조회 완료 · API 키 없이 공개 목록 확인'))
  }catch(e){if(request===catalogBrowseSeq.current)setCatalogMessage((e as Error).message)}
  finally{if(request===catalogBrowseSeq.current)setCatalogBusy(false)}
 }
 async function ensureCatalogCredential(entry:CatalogProvider){
  const providers=await get<Array<{id:string;baseUrl:string;model?:string;hasKey?:boolean}>>('/api/providers')
  const baseUrl=entry.api.replace(/\/$/,'')
  const linked=providers.find(p=>p.hasKey&&p.baseUrl.replace(/\/$/,'')===baseUrl)
  const key=catalogKey.trim()
  if(!key&&!linked)throw Error('모델 목록은 API 키 없이 조회할 수 있습니다. 채팅에 등록하려면 API 키를 입력하거나 기존 인증을 연결하세요.')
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
    setCatalogMessage('이미 채팅에 연결된 모델입니다.');return
   }
   const blank=!key?providers.find(p=>p.baseUrl.replace(/\/$/,'')===baseUrl&&!p.model&&p.hasKey):undefined
   const saved=await post<{id:string}>('/api/providers',{id:blank?.id,name:entry.name+' · '+catalogModel,baseUrl,kind:catalogProviderKind(entry),apiKey:key||undefined,credentialSourceId:key?undefined:linked?.id,model:catalogModel,enabled:true,local:false,toolMode:'auto'})
   setCatalogProviderId(saved.id)
   setRegistered({providerId:saved.id,model:catalogModel,source:'catalog'})
   await onProviderAdded()
   setCatalogMessage('모델이 채팅에 등록됐습니다.')
  }catch(e){setCatalogMessage((e as Error).message)}finally{setCatalogBusy(false)}
 }
 async function importCatalogModels(){
  const entry=catalog.find(p=>p.id===catalogId)
  if(!entry||!catalogModels.length)return
  setCatalogBusy(true);setCatalogMessage('모델 일괄 등록 중…')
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
   setCatalogMessage('전체 '+catalogModels.length+'개 중 신규 '+added+'개 등록 · 중복 제외')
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
  setRouterBusy(true);setRouterMessage('공개 무료 모델 조회 중…')
  try{
   const {models,message}=await getOpenRouterFreeModels()
   setRouterMessage(message||('OpenRouter 무료 텍스트 모델 '+models.length+'개 조회 · API 키 불필요'))
  }catch(error){setRouterMessage((error as Error).message)}finally{setRouterBusy(false)}
 }
 async function ensureOpenRouterCredential(){
  const baseUrl='https://openrouter.ai/api/v1'
  const existing=await get<Array<{id:string;baseUrl:string;model?:string;hasKey?:boolean}>>('/api/providers')
  const linked=existing.find(p=>p.hasKey&&p.baseUrl.replace(/\/$/,'')===baseUrl)
  const key=routerKey.trim()
  if(!key&&!linked)throw Error('공개 무료 모델은 키 없이 조회됩니다. 채팅 등록에는 OpenRouter API 키 또는 기존 연결이 필요합니다.')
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
    setRouterMessage('이미 연결된 모델입니다. 바로 채팅에서 이용할 수 있습니다.')
    return
   }
   const saved=await post<{id:string}>('/api/providers',{name:'OpenRouter 무료 · '+(selectedModel.name||selectedModel.id),baseUrl,kind:'openai',apiKey:key||undefined,credentialSourceId:key?undefined:linked?.id,model:selectedModel.id,enabled:true,local:false,toolMode:'auto'})
   setRegistered({providerId:saved.id,model:selectedModel.id,source:'openrouter'})
   await onProviderAdded()
   setRouterMessage('선택한 무료 모델을 채팅에 등록했습니다.')
  }catch(error){setRouterMessage((error as Error).message)}finally{setRouterBusy(false)}
 }
 async function importOpenRouterFree(){
  setRouterBusy(true);setRouterMessage('무료 모델 등록 중…')
  try{
   const {baseUrl,existing,linked,key}=await ensureOpenRouterCredential()
   const free=routerModels.length?routerModels:(await getOpenRouterFreeModels()).models
   const known=new Set(existing.filter(p=>p.baseUrl.replace(/\/$/,'')===baseUrl&&p.hasKey).map(p=>p.model))
   let added=0
   for(const model of free){
    if(!model.id||known.has(model.id))continue
    await post('/api/providers',{name:'OpenRouter 무료 · '+(model.name||model.id),baseUrl,kind:'openai',apiKey:key||undefined,credentialSourceId:key?undefined:linked?.id,model:model.id,enabled:true,local:false,toolMode:'auto'})
    known.add(model.id);added++
   }
   await onProviderAdded()
   setRouterMessage('무료 '+free.length+'개 확인, 신규 '+added+'개 등록, 중복 제외')
  }catch(error){setRouterMessage((error as Error).message)}finally{setRouterBusy(false)}
 }
 async function register(){
  if(!token||!selected)return
  setBusy(true);setMessage('')
  // The relay publishes a readable name next to the routing id; keep the id
  // for requests and use the name only for what the owner sees.
  const selectedModel=models.find(model=>model.id===selected)
  const label=selectedModel?.name||selected
  const publishedContext=publishedModelContext(selectedModel)
  try{
   const existing=await get<Array<{id:string;baseUrl:string;model:string;contextTokens?:number;maxOutputTokens?:number}>>('/api/providers')
   const match=existing.find(p=>p.baseUrl.replace(/\/$/,'')===cloudUrl+'/v1'&&p.model===selected)
   if(match){
    await post('/api/providers',{id:match.id,name:'DOMINION Cloud · '+label,baseUrl:cloudUrl+'/v1',kind:'openai',apiKey:token,model:selected,enabled:true,local:false,toolMode:'compat',contextTokens:publishedContext??match.contextTokens,maxOutputTokens:match.maxOutputTokens})
    setRegistered({providerId:match.id,model:selected,source:'cloud'})
    await onProviderAdded()
    setMessage('기존 모델의 로그인 세션을 갱신했습니다.')
    return
   }
   const saved=await post<{id:string}>('/api/providers',{name:'DOMINION Cloud · '+label,baseUrl:cloudUrl+'/v1',kind:'openai',apiKey:token,model:selected,enabled:true,local:false,toolMode:'compat',...(publishedContext?{contextTokens:publishedContext}:{})})
   setRegistered({providerId:saved.id,model:selected,source:'cloud'})
   await onProviderAdded()
   setMessage('모델이 등록됐습니다. 채팅에서 선택해 사용하세요.')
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
  {!hideManagementNavigation&&<div className="flex flex-wrap gap-2 border-b border-divider pb-3 mb-3" role="tablist" aria-label="모델 연결 관리">
   <button type="button" role="tab" aria-selected={managementTab==='cloud'} onClick={()=>setManagementTab('cloud')} className={`rounded-lg px-3 py-2 text-ui-xs ${managementTab==='cloud'?'bg-brand text-white':'border'}`}>DOMINION Cloud</button>
   <button type="button" role="tab" aria-selected={managementTab==='providers'} onClick={()=>{setManagementTab('providers');if(!catalog.length)void loadCatalog()}} className={`rounded-lg px-3 py-2 text-ui-xs ${managementTab==='providers'?'bg-brand text-white':'border'}`}>업체·모델 연결</button>
  </div>}
  {managementTab==='cloud'&&<><strong className="text-ui-sm">{token?'DOMINION Cloud · 내 계정':'DOMINION Cloud · 간편 로그인'}</strong>
  <p className="mt-1 text-ui-xs text-muted">{token?'로그인 상태입니다. Cloud 모델과 내 이용권을 관리할 수 있습니다.':'로그인 없이도 로컬 모델과 직접 등록한 API를 사용할 수 있습니다. Cloud 모델을 사용하려면 로그인하세요.'}</p>
  {!token&&cloudUrl&&<div className="mt-3">
   <button type="button" onClick={()=>setShowLoginOptions(true)} className="rounded-lg bg-brand px-4 py-2 text-ui-xs font-semibold text-white">가입 · 로그인</button>
   {showLoginOptions&&<div role="dialog" aria-modal="true" aria-label="DOMINION 가입 및 로그인" className="fixed inset-0 z-[100] flex items-center justify-center bg-black/50 p-4" onClick={()=>setShowLoginOptions(false)}>
    <div className="w-full max-w-sm rounded-xl bg-white p-5 shadow-xl" onClick={event=>event.stopPropagation()}>
     <div className="flex items-center justify-between gap-3"><strong className="text-base">DOMINION 가입 · 로그인</strong><button type="button" onClick={()=>setShowLoginOptions(false)} aria-label="닫기" className="rounded-lg border px-3 py-1">닫기</button></div>
     <p className="my-3 text-ui-xs text-muted">처음 인증하면 자동 가입됩니다. 로그인 없이도 로컬 모델과 개인 API를 사용할 수 있습니다.</p>
     <div className="flex flex-col items-start gap-3">
      {desktopGoogleReady?
       <button type="button" onClick={()=>void startNativeGoogle()} disabled={busy||Boolean(nativeFlow)} className="w-full rounded-lg border border-divider bg-white px-4 py-3 text-ui-sm font-semibold text-ink disabled:opacity-60">
        {nativeFlow?'Google 인증 완료를 기다리는 중…':'Google로 계속하기'}
       </button>
       :googleClientId?<div ref={button} aria-label="Google 계정으로 계속하기"/>:<button type="button" disabled className="w-full rounded-lg border px-4 py-2 text-ui-xs opacity-60">Google로 계속하기 · 설정 확인 중</button>}
      <p className="text-ui-tiny text-muted">Google 계정으로 가입하고 로그인합니다. 비밀번호는 DOMINION에 입력하지 않습니다.</p>
      {emailReady&&<CloudEmailLogin cloudUrl={cloudUrl} onSuccess={emailLoginComplete}/>}
      {message&&<p role="status" className="text-ui-xs text-brand-hover">{message}</p>}
     </div>
    </div>
   </div>}
  </div>}
  {!cloudUrl&&<p className="mt-2 text-ui-xs text-muted">DOMINION Cloud 서버 주소가 설정되지 않았습니다.</p>}
  {token&&<div className="mt-3 flex flex-wrap items-center gap-2">
   <input aria-label="모델 검색" value={modelSearch} onChange={e=>setModelSearch(e.target.value)} placeholder="모델 이름 또는 업체 검색" className="min-w-0 flex-1 rounded-lg border px-3 py-2 text-ui-xs"/>
   <select aria-label="모델 요금 필터" value={modelFilter} onChange={e=>setModelFilter(e.target.value as 'all'|'free'|'paid')} className="rounded-lg border px-3 py-2 text-ui-xs">
    <option value="all">전체</option><option value="free">무료</option><option value="paid">유료</option>
   </select>
   <select aria-label="DOMINION 모델" value={models.some(model=>model.id===selected&&(modelFilter==='all'||(modelFilter==='free'?model.free:!model.free))&&(model.id+' '+(model.name||'')+' '+(model.provider||'')).toLowerCase().includes(modelSearch.toLowerCase()))?selected:''} onChange={e=>setSelected(e.target.value)} className="min-w-0 flex-1 rounded-lg border px-3 py-2 text-ui-xs">
    <option value="" disabled>모델을 선택하세요</option>
    {models.filter(model=>(modelFilter==='all'||(modelFilter==='free'?model.free:!model.free))&&(model.id+' '+(model.name||'')+' '+(model.provider||'')).toLowerCase().includes(modelSearch.toLowerCase())).map(model=><option key={model.id} value={model.id}>{model.name||model.id} · {model.free?'무료':'유료'}{model.provider?' · '+model.provider:''}</option>)}
   </select>
   <button type="button" disabled={busy||!selected||!models.some(model=>model.id===selected&&(modelFilter==='all'||(modelFilter==='free'?model.free:!model.free))&&(model.id+' '+(model.name||'')+' '+(model.provider||'')).toLowerCase().includes(modelSearch.toLowerCase()))} onClick={()=>void register()} className="rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white disabled:opacity-50">모델 등록</button>
  </div>}
  {token&&<div className="mt-3 rounded-xl border border-divider bg-white p-3 text-ui-xs">
   <div className="flex flex-wrap items-center justify-between gap-2"><span>내 구독: <strong>{billing?.plan==='pro'?'Pro':'무료'}</strong>{billing?.valid_until&&billing.plan==='pro'?' · 만료 '+new Date(billing.valid_until*1000).toLocaleDateString('ko-KR'):''}</span>
    <button type="button" className="rounded-lg border px-3 py-2" onClick={()=>setShowCheckout(true)}>요금제 · 결제</button></div>
   <div className="mt-2 flex flex-wrap items-center gap-2"><span className="text-muted">유료 API 본인확인: {identity?.verified?'완료':'미완료'}</span>{!identity?.verified&&<button type="button" disabled={identityBusy} onClick={()=>void verifyIdentity()} className="rounded-lg border px-3 py-2">{identityBusy?'인증 진행 중…':'PASS · 간편 본인확인'}</button>}</div>
   {billingMessage&&<p role="status" className="mt-2">{billingMessage}</p>}
  </div>}
  {token&&billing&&<p className="mt-2 text-ui-xs text-muted" role="status">DOMINION 무료 AI: 오늘 {billing.free_daily_used ?? 0} / {billing.free_daily_limit ?? 20}회 사용 · 남은 {billing.free_daily_remaining ?? 0}회 (매일 오전 9시 KST 초기화)</p>}
  {token&&showCheckout&&<div role="dialog" aria-modal="true" aria-label="DOMINION 구독 결제" className="mt-3 rounded-xl border border-divider bg-white p-4">
   <div className="flex items-center justify-between"><strong>DOMINION Pro · 구독 결제</strong><button type="button" onClick={()=>setShowCheckout(false)}>닫기</button></div>
   <p className="mt-2 text-ui-xs">무료 플랜은 계속 이용할 수 있습니다. Pro는 결제일부터 30일 이용권이며 자동 갱신되지 않습니다.</p>
   <p className="mt-2 text-ui-base font-semibold">{billing?.pro_price_krw?.toLocaleString('ko-KR')||'가격 미설정'}원 / 30일</p>
   <button type="button" disabled={!billing?.checkout_enabled||billingBusy} onClick={()=>void startCheckout()} className="mt-3 rounded-lg bg-brand px-4 py-2 text-white disabled:opacity-50">{billingBusy?'결제창 여는 중…':billing?.checkout_enabled?'토스페이먼츠 결제하기':'결제 준비 중'}</button>
   {!billing?.checkout_enabled&&<p className="mt-2 text-ui-xs">운영자 결제 키와 요금 설정 후 테스트 결제를 시작할 수 있습니다.</p>}
  </div>}
  {registered?.source==='cloud'&&<button type="button" onClick={goToRegisteredChat} className="mt-2 rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white">등록한 모델로 채팅하기</button>}
  {token&&<CloudLinkPanel token={token}/>}
  {token&&<CloudAppConnections key={token} cloudUrl={cloudUrl} token={token}/>}
  {token&&<button type="button" className="mt-3 rounded-lg border px-3 py-2 text-ui-xs" onClick={logout}>로그아웃</button>}
  </>}
  {managementTab==='providers'&&<div className="mt-4 border-t border-divider pt-4">

   <div className="mt-3"><strong className="text-ui-sm">AI 업체 통합 연결 · models.dev</strong>
   <p className="mt-1 text-ui-xs text-muted">업체 선택 → 공개 모델 조회·검색 (API 키 불필요) → 채팅 등록 시 인증 연결 · 공개 모델 목록과 실제 사용 권한은 다를 수 있습니다.</p>
   <div className="mt-2 flex flex-wrap gap-2">
    <button type="button" disabled={catalogBusy} onClick={()=>void loadCatalog()} className="rounded-lg border px-3 py-2 text-ui-xs">업체 목록 불러오기</button>
    <input aria-label="AI 업체 검색" value={catalogSearch} onChange={e=>{setCatalogSearch(e.target.value);setProviderPage(0)}} placeholder="업체 이름 검색" className="min-w-0 flex-1 rounded-lg border px-3 py-2 text-ui-xs"/>
   </div>
   {catalog.length>0&&<div className="mt-2 flex flex-wrap items-center gap-2 text-ui-xs">
    <span className="text-muted">{filteredCatalog.length} / {catalog.length}개 업체</span>
    <label className="flex items-center gap-1"><input type="checkbox" checked={providerMinModels} onChange={e=>{setProviderMinModels(e.target.checked);setProviderPage(0)}}/>모델 있는 업체만</label>
   </div>}
   {catalog.length>0&&<div className="mt-2 flex flex-wrap gap-2"><select aria-label="업체 정렬" value={providerSort} onChange={e=>{setProviderSort(e.target.value as 'name'|'models');setProviderPage(0)}} className="rounded-lg border px-3 py-2 text-ui-xs"><option value="name">이름순</option><option value="models">모델 많은 순</option></select>
    <select aria-label="AI 업체 선택" value={catalogId} onChange={e=>{const id=e.target.value;setRegistered(null);setCatalogId(id);setCatalogModels([]);setCatalogModel('');setCatalogModelSearch('');setCatalogKey('');setCatalogProviderId('');setCatalogMessage('');void loadCatalogModels(id)}} className="min-w-0 flex-1 rounded-lg border px-3 py-2 text-ui-xs">
     <option value="">업체를 선택하세요</option>
     {visibleCatalog.map(p=><option key={p.id} value={p.id}>{p.name} ({p.models})</option>)}
    </select>
    <div className="flex items-center gap-2 text-ui-xs"><button type="button" className="rounded border px-2 py-1" disabled={providerPage===0} onClick={()=>{catalogBrowseSeq.current++;setCatalogBusy(false);setProviderPage(p=>Math.max(0,p-1));setCatalogId('');setCatalogModels([]);setCatalogKey('');setCatalogModel('');setCatalogProviderId('')}}>이전</button><span>{providerPage+1} / {providerPageCount}</span><button type="button" className="rounded border px-2 py-1" disabled={providerPage+1>=providerPageCount} onClick={()=>{catalogBrowseSeq.current++;setCatalogBusy(false);setProviderPage(p=>p+1);setCatalogId('');setCatalogModels([]);setCatalogKey('');setCatalogModel('');setCatalogProviderId('')}}>다음</button></div>
    <button type="button" disabled={catalogBusy||!catalogId} onClick={()=>void loadCatalogModels()} className="rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white disabled:opacity-50">{catalogBusy?'조회 중…':'모델 조회 (키 불필요)'}</button>
   </div>}
   {catalogModels.length>0&&<div className="mt-3 rounded-xl border border-divider bg-white p-3">
    <div className="flex flex-wrap items-center justify-between gap-2 text-ui-xs"><strong>공개 모델 목록 · {filteredModels.length} / {catalogModels.length}개</strong><span className="text-muted">API 키 없이 검색 가능</span></div>
    <input aria-label="업체 모델 검색" value={catalogModelSearch} onChange={e=>setCatalogModelSearch(e.target.value)} placeholder="모델 이름 또는 ID 검색" className="mt-2 w-full rounded-lg border px-3 py-2 text-ui-xs"/>
    {visibleModels.length>0?<select aria-label="공개 업체 모델 선택" value={visibleModels.some(m=>m.id===catalogModel)?catalogModel:''} onChange={e=>setCatalogModel(e.target.value)} className="mt-2 w-full rounded-lg border px-3 py-2 text-ui-xs">
     <option value="">모델을 선택하세요</option>
     {visibleModels.map(m=><option key={m.id} value={m.id}>{m.name||m.id} · {m.id}</option>)}
    </select>:<p className="mt-2 text-ui-tiny text-muted">검색된 모델이 없습니다.</p>}
    {filteredModels.length>100&&<p className="mt-1 text-ui-tiny text-muted">처음 100개만 표시합니다. 검색어로 모델을 좁혀 주세요.</p>}
    {catalogModels.find(m=>m.id===catalogModel)&&<p className="mt-2 break-all text-ui-tiny leading-5 text-ink-muted">모델 ID: {catalogModel}{catalogModels.find(m=>m.id===catalogModel)?.context?' · 컨텍스트 '+catalogModels.find(m=>m.id===catalogModel)?.context?.toLocaleString()+' 토큰':''}{catalogModels.find(m=>m.id===catalogModel)?.reasoning===true?' · 추론 지원':''}{catalogModels.find(m=>m.id===catalogModel)?.toolCall===true?' · 도구 호출 지원':''}</p>}
    <div className="mt-3 flex flex-wrap gap-2 border-t border-divider-soft pt-3">
     <input type="password" autoComplete="off" aria-label="업체 API 키 (등록 시에만 필요)" value={catalogKey} onChange={e=>setCatalogKey(e.target.value)} placeholder="채팅 등록용 API 키 (조회에는 불필요)" className="min-w-0 flex-1 rounded-lg border px-3 py-2 text-ui-xs"/>
     <button type="button" disabled={catalogBusy||!visibleModels.some(m=>m.id===catalogModel)} onClick={()=>void saveCatalogModel()} className="rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white disabled:opacity-50">선택 모델 채팅 등록</button>
     <button type="button" disabled={catalogBusy} onClick={()=>void importCatalogModels()} className="rounded-lg border px-3 py-2 text-ui-xs disabled:opacity-50">전체 등록</button>
    </div>
    <p className="mt-2 text-ui-tiny text-muted">조회는 무료 공개 메타데이터입니다. 실제 모델 호출에는 해당 업체의 인증 및 사용 권한이 필요할 수 있습니다.</p>
   </div>}
   {catalog.length>0&&<p className="mt-2 text-ui-xs text-muted">검색 결과 {filteredCatalog.length}개 / 전체 {catalog.length}개 업체 · 중복 ID 제외</p>}
   <p className="mt-2 text-ui-xs text-muted">공개 모델 목록은 API 키 없이 조회할 수 있습니다. 채팅 등록·호출에는 API 키 또는 기존 인증이 필요할 수 있습니다.</p>
   {catalogMessage&&<p role="status" className="mt-2 text-ui-xs text-muted">{catalogMessage}</p>}
   {registered?.source==='catalog'&&<button type="button" onClick={goToRegisteredChat} className="mt-2 rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white">등록한 모델로 채팅하기</button>}
   </div>
  </div>}
  {managementTab==='providers'&&<div className="mt-4 border-t border-divider pt-4">
   <strong className="text-ui-sm">OpenRouter 무료 모델 일괄 등록</strong>
   <p className="mt-1 text-ui-xs text-muted">공개 무료 모델 이름·ID 검색은 API 키가 필요하지 않습니다. 실제 채팅 등록 시에만 키를 입력하세요.</p>
   <div className="mt-2 flex flex-wrap gap-2">
    <button type="button" disabled={routerBusy} onClick={()=>void browseOpenRouterFree()} className="rounded-lg border px-3 py-2 text-ui-xs disabled:opacity-50">{routerBusy?'조회 중…':'무료 모델 조회 (키 불필요)'}</button>
    <input aria-label="OpenRouter 무료 모델 검색" value={routerSearch} onChange={e=>setRouterSearch(e.target.value)} placeholder="무료 모델 이름 검색" className="min-w-0 flex-1 rounded-lg border px-3 py-2 text-ui-xs"/>
   </div>
   {routerModels.length>0&&<div className="mt-2 max-h-48 overflow-y-auto rounded-lg border bg-white px-3 py-2 text-ui-tiny text-ink-muted">
    <strong>공개 무료 모델 · {filteredRouterModels.length} / {routerModels.length}개</strong>
    {filteredRouterModels.slice(0,60).map(m=><button type="button" key={m.id} aria-pressed={routerSelected===m.id} onClick={()=>{setRouterSelected(m.id);setRegistered(null)}} className={'block w-full border-b border-divider-soft px-1 py-1.5 text-left hover:bg-surface-soft '+(routerSelected===m.id?'bg-brand-subtle':'')}><span className="font-semibold">{m.name||m.id}</span><span className="ml-2 break-all text-muted">{m.id}</span>{m.context?' · '+m.context.toLocaleString()+' 토큰':''}</button>)}
    {filteredRouterModels.length>60&&<p className="mt-2 text-muted">처음 60개만 표시합니다. 검색어로 좁혀 주세요.</p>}
   </div>}
   <div className="mt-2 flex flex-wrap gap-2">
    <input type="password" autoComplete="off" aria-label="OpenRouter API 키 (등록 시에만 필요)" value={routerKey} onChange={e=>setRouterKey(e.target.value)} placeholder="채팅 등록용 API 키" className="min-w-0 flex-1 rounded-lg border px-3 py-2 text-ui-xs"/>
    <button type="button" disabled={routerBusy||!routerSelected} onClick={()=>void saveOpenRouterModel()} className="rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white disabled:opacity-50">{routerBusy?'등록 중…':'선택 모델 등록'}</button>
    <button type="button" disabled={routerBusy||!routerModels.length} onClick={()=>void importOpenRouterFree()} className="rounded-lg border px-3 py-2 text-ui-xs disabled:opacity-50">전체 등록</button>
   </div>
   {routerMessage&&<p role="status" className="mt-2 text-ui-xs text-muted">{routerMessage}</p>}
   {registered?.source==='openrouter'&&<button type="button" onClick={goToRegisteredChat} className="mt-2 rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white">등록한 모델로 채팅하기</button>}
  </div>}
 </section>
}
