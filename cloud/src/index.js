import {providerModels, callFreeProvider, orderProviders} from './free_provider_router.js';
import {emailLoginReady, startEmailLogin, verifyEmailLogin, pollEmailLogin} from './email_auth.js';
import {voiceRoute} from './voice.js';
import {dictationRoute,dictationStream} from './dictation.js';
import {serviceConnectionRoute} from './service_connections.js';
import {messengerRoute} from './messenger.js';
import {realtimeRoute,voiceCompletion} from './realtime.js';
import {nativeUiRoute} from './native_ui_screens.js';
import {workRoute,tickWork} from './work_sessions.js';
import {browserSessionRoute} from './browser_session.js';
import {phoneProxyRoute} from './phone_proxy.js';
import {jobRoute,tickJobs} from './agent_jobs.js';
import {b64url, hash, randomToken} from './token_crypto.js';
import {pushConfig,registerAppPush} from './mobile_push.js';
import {appAccount,isAppRequest,startMobileSession,appStatus,renewMobileApp,disconnectApp,pendingApp,approveApp} from './app_auth.js';
import {mobileSignInPage,mobileSignInCompletePage} from './mobile_sign_in.js';
// The already-provisioned storage namespace must retain its exported class
// until its data retirement is separately authorized. It has no routes,
// WebSocket, RPC, or device execution implementation.
export class AssistantSocket {
  async fetch(){return new Response('This service has been retired',{status:410});}
}
// DOMINION account gateway: no Nous credentials and no shared client-side API key.
// Cloudflare Worker + D1. Credits are integer micro-KRW (one KRW = 1,000 units).
const json = (data, status = 200, headers = {}) => new Response(JSON.stringify(data), {
  status, headers: { 'content-type': 'application/json; charset=utf-8', 'cache-control': 'no-store', ...headers }
});
const bytes = text => new TextEncoder().encode(text);
const unb64 = text => Uint8Array.from(atob(text.replace(/-/g, '+').replace(/_/g, '/') + '='.repeat((4 - text.length % 4) % 4)), c => c.charCodeAt(0));
const err = (message, status = 400) => json({ error: message }, status);
const now = () => Math.floor(Date.now() / 1000);
const maxBody = async (request, limit = 150000) => {
  if (Number(request.headers.get('content-length') || 0) > limit) throw new Error('Request too large');
  const text = await request.text();
  if (text.length > limit) throw new Error('Request too large');
  return JSON.parse(text);
};
function isAllowedOrigin(origin, env) {
  const configured=String(env.ALLOWED_ORIGIN||'').split(',').map(x=>x.trim()).filter(Boolean);
  return Boolean(origin && (configured.includes(origin) || ['http://127.0.0.1:4318', 'http://localhost:4318'].includes(origin)));
}
function cors(origin, env) {
  return isAllowedOrigin(origin, env) ? {
    'access-control-allow-origin': origin,
    'access-control-allow-methods': 'POST, GET, OPTIONS',
    'access-control-allow-headers': 'content-type, authorization',
    'access-control-max-age': '600',
    'access-control-expose-headers': 'x-dominion-free-remaining',
    vary: 'Origin'
  } : {};
}
async function verifyGoogle(idToken, env) {
  const parts = idToken.split('.');
  if (parts.length !== 3) throw new Error('Invalid Google token');
  const header = JSON.parse(new TextDecoder().decode(unb64(parts[0])));
  const claims = JSON.parse(new TextDecoder().decode(unb64(parts[1])));
  if (header.alg !== 'RS256' || !header.kid || ((!env.GOOGLE_CLIENT_ID && !env.GOOGLE_DESKTOP_CLIENT_ID) || !(claims.aud===env.GOOGLE_CLIENT_ID || claims.aud===env.GOOGLE_DESKTOP_CLIENT_ID)) ||
      !['accounts.google.com', 'https://accounts.google.com'].includes(claims.iss) ||
      !claims.sub || !Number.isSafeInteger(claims.exp) || claims.exp <= now() ||
      !Number.isSafeInteger(claims.iat) || claims.iat > now() + 60) throw new Error('Invalid Google claims');
  const res = await fetch('https://www.googleapis.com/oauth2/v3/certs');
  if (!res.ok) throw new Error('Google keys unavailable');
  const jwk = (await res.json()).keys.find(k => k.kid === header.kid && k.kty === 'RSA' && k.use === 'sig');
  if (!jwk) throw new Error('Unknown Google signing key');
  const key = await crypto.subtle.importKey('jwk', jwk, { name: 'RSASSA-PKCS1-v1_5', hash: 'SHA-256' }, false, ['verify']);
  if (!await crypto.subtle.verify('RSASSA-PKCS1-v1_5', key, unb64(parts[2]), bytes(parts[0] + '.' + parts[1])))
    throw new Error('Invalid Google signature');
  return claims;
}
async function account(request, env) {
  if(isAppRequest(request))return appAccount(request,env);
  const token = /^Bearer ([A-Za-z0-9_-]{32,})$/.exec(request.headers.get('authorization') || '')?.[1];
  if (!token) return null;
  return env.DB.prepare('SELECT a.id, a.credits FROM sessions s JOIN accounts a ON a.id=s.account_id WHERE s.token_hash=? AND s.expires_at>?')
    .bind(await hash(token), now()).first();
}
async function login(request, env) {
  const { credential } = await maxBody(request);
  if (typeof credential !== 'string' || credential.length > 10000) return err('Google credential required');
  if(!env.GOOGLE_CLIENT_ID)return err('Google login not configured',503);
  const google = await verifyGoogle(credential, env);
  const id = 'google:' + google.sub;
  const token = await createSession(env, id, google.email);
  return json({ token, expires_in: 90 * 86400, account_id: id });
}

// Desktop PKCE code exchange: the client secret never leaves the Worker.
// The desktop app posts the one-time code + PKCE verifier; we exchange it
// server-side and mint a normal DOMINION session from the ID token.
// Google desktop-type clients reject token requests without client_secret
// ("client_secret is missing"), which is why direct app-side exchange fails.
async function googleCodeLogin(request, env) {
  if (!env.GOOGLE_DESKTOP_CLIENT_ID || !env.GOOGLE_DESKTOP_CLIENT_SECRET) return err('Desktop Google login not configured', 503);
  let body; try { body = await maxBody(request, 8192); } catch { return err('Invalid login request', 400); }
  const { code, code_verifier, redirect_uri } = body || {};
  if (typeof code !== 'string' || !code || code.length > 2048 ||
      typeof code_verifier !== 'string' || code_verifier.length < 43 || code_verifier.length > 128 ||
      typeof redirect_uri !== 'string' || !/^http:\/\/(127\.0\.0\.1|localhost):\d+\/api\/cloud-auth\/google\/callback$/.test(redirect_uri))
    return err('Invalid login request', 400);
  const exchanged = await fetch('https://oauth2.googleapis.com/token', {
    method: 'POST',
    headers: { 'content-type': 'application/x-www-form-urlencoded' },
    body: new URLSearchParams({
      grant_type: 'authorization_code',
      code,
      client_id: env.GOOGLE_DESKTOP_CLIENT_ID,
      client_secret: env.GOOGLE_DESKTOP_CLIENT_SECRET,
      redirect_uri,
      code_verifier,
    }).toString(),
  });
  if (!exchanged.ok) return err('Google token exchange denied', 502);
  const oauth = await exchanged.json().catch(() => null);
  const credential = oauth?.id_token;
  if (typeof credential !== 'string' || !credential) return err('Google token exchange denied', 502);
  const google = await verifyGoogle(credential, env);
  const id = 'google:' + google.sub;
  const token = await createSession(env, id, google.email);
  return json({ token, expires_in: 90 * 86400, account_id: id });
}


// Native sign-in uses the pending device's secret and a Google-signed nonce.
// The native token is bound to a mobile-only challenge.
export async function mobileGoogleLogin(request,env,verify=verifyGoogle) {
  const bearer=/^Bearer (dapp_[A-Za-z0-9_-]{43})$/.exec(request.headers.get('authorization')||'')?.[1];
  if(!bearer)return err('Device login proof required',401);
  if(!env.GOOGLE_CLIENT_ID)return err('Google login not configured',503);
  let body;try{body=await maxBody(request,12000)}catch{return err('Invalid login request',400)}
  if(!body||typeof body.id!=='string'||!/^[A-Za-z0-9_-]{43}$/.test(body.id)||
      typeof body.credential!=='string'||!body.credential||body.credential.length>10000)return err('Invalid login request',400);
  const pending=await env.DB.prepare("SELECT id,created_at FROM app_sessions WHERE id=? AND token_hash=? AND app_name='DOMINION Mobile' AND capability='inference' AND status='pending' AND expires_at>?")
    .bind(body.id,await hash(bearer),now()).first();
  if(!pending)return err('Login request expired or invalid',409);
  let identity;
  try{identity=await verify(body.credential,env)}catch{return err('Google authentication failed',401)}
  if(identity.aud!==env.GOOGLE_CLIENT_ID||identity.nonce!==pending.id||
     typeof identity.sub!=='string'||!identity.sub||!Number.isSafeInteger(identity.iat)||
     identity.iat<pending.created_at-60)return err('Google login challenge mismatch',403);
  const id='google:'+identity.sub;
  await env.DB.prepare("INSERT INTO accounts(id,email,credits,created_at) VALUES(?,?,0,?) ON CONFLICT(id) DO UPDATE SET email=excluded.email")
    .bind(id,identity.email_verified===true?String(identity.email||'').slice(0,320):'',now()).run();
  return approveApp(env,pending.id,id);
}

// Authorization-code login. A random state is bound to a short-lived browser
// cookie; provider tokens never reach the mobile app.
const oauthProviders = {
  kakao: { authorize:'https://kauth.kakao.com/oauth/authorize', token:'https://kauth.kakao.com/oauth/token', profile:'https://kapi.kakao.com/v2/user/me' },
  naver: { authorize:'https://nid.naver.com/oauth2.0/authorize', token:'https://nid.naver.com/oauth2.0/token', profile:'https://openapi.naver.com/v1/nid/me' },
  apple: { authorize:'https://appleid.apple.com/auth/authorize', token:'https://appleid.apple.com/auth/token' }
};
function oauthConfig(provider, env) {
  if(!Object.hasOwn(oauthProviders,provider))return null;
  const prefix=provider.toUpperCase();
  const id=env[prefix+'_CLIENT_ID'], secret=env[prefix+'_CLIENT_SECRET'];
  return id&&secret ? {id,secret,...oauthProviders[provider]} : null;
}
async function verifyApple(token,clientId,nonce) {
  if(typeof token!=='string'||token.length>10000)throw Error('Apple token missing');
  const parts=token.split('.');
  if(parts.length!==3)throw Error('Invalid Apple token');
  const header=JSON.parse(new TextDecoder().decode(unb64(parts[0])));
  const claims=JSON.parse(new TextDecoder().decode(unb64(parts[1])));
  if(header.alg!=='RS256'||typeof header.kid!=='string'||claims.iss!=='https://appleid.apple.com'||
     claims.aud!==clientId||claims.nonce!==nonce||typeof claims.sub!=='string'||!claims.sub||
     !Number.isSafeInteger(claims.exp)||claims.exp<=now()||!Number.isSafeInteger(claims.iat)||
     claims.iat>now()+60||claims.iat<now()-660)throw Error('Invalid Apple claims');
  const response=await fetch('https://appleid.apple.com/auth/keys',{signal:AbortSignal.timeout(12000)});
  if(!response.ok)throw Error('Apple keys unavailable');
  const jwk=(await response.json()).keys?.find(k=>k.kid===header.kid&&k.kty==='RSA'&&k.use==='sig'&&k.alg==='RS256');
  if(!jwk)throw Error('Unknown Apple signing key');
  const key=await crypto.subtle.importKey('jwk',jwk,{name:'RSASSA-PKCS1-v1_5',hash:'SHA-256'},false,['verify']);
  if(!await crypto.subtle.verify('RSASSA-PKCS1-v1_5',key,unb64(parts[2]),bytes(parts[0]+'.'+parts[1])))
    throw Error('Invalid Apple signature');
  return claims;
}
async function createSession(env,id,email) {
  await env.DB.prepare('INSERT INTO accounts(id,email,credits,created_at) VALUES(?,?,0,?) ON CONFLICT(id) DO UPDATE SET email=excluded.email')
    .bind(id,String(email||'').slice(0,320),now()).run();
  const token=randomToken();
  await env.DB.prepare('INSERT INTO sessions(token_hash,account_id,expires_at) VALUES(?,?,?)')
    .bind(await hash(token),id,now()+90*86400).run();
  return token;
}
function oauthCookie(provider,value,maxAge) {
  return 'dominion_oauth_'+provider+'='+value+'; HttpOnly; Secure; SameSite=Lax; Path=/v1/auth/'+provider+'; Max-Age='+maxAge;
}
async function oauthStart(request,env,provider) {
  const config=oauthConfig(provider,env);
  if(!config)return err('Login provider not configured',503);
  const appCode=new URL(request.url).searchParams.get('app_code');
  if(provider==='apple'&&!appCode)return err('Mobile login request required',400);
  if(appCode!==null){
    const pending=await pendingApp(env,appCode);
    if(!pending||pending.app_name!=='DOMINION Mobile'||pending.capability!=='inference')
      return err('Mobile login request unavailable',404);
  }
  const state=randomToken();
  const callback=new URL('/v1/auth/'+provider+'/callback',request.url).href;
  const url=new URL(config.authorize);
  url.searchParams.set('response_type','code');
  url.searchParams.set('client_id',config.id);
  url.searchParams.set('redirect_uri',callback);
  url.searchParams.set('state',state);
  if(provider==='apple'){
    // No name/email scopes: Apple permits a top-level GET callback, preserving
    // the SameSite=Lax state cookie without weakening its CSRF protection.
    url.searchParams.set('response_mode','query');
    url.searchParams.set('nonce',state);
  }
  return new Response(null,{status:302,headers:{location:url.href,'set-cookie':oauthCookie(provider,appCode?state+'.'+appCode:state,600),'cache-control':'no-store'}});
}
async function oauthCallback(request,env,provider) {
  const config=oauthConfig(provider,env);
  if(!config)return err('Login provider not configured',503);
  const url=new URL(request.url),state=url.searchParams.get('state')||'';
  const cookie=(request.headers.get('cookie')||'').split(';').map(x=>x.trim()).find(x=>x.startsWith('dominion_oauth_'+provider+'='))?.split('=')[1];
  const parts=String(cookie||'').split('.');
  const [expectedState,appCode]=parts;
  if(parts.length>2||!/^[A-Za-z0-9_-]{43}$/.test(expectedState)||!/^[A-Za-z0-9_-]{43}$/.test(state)||state.length!==expectedState.length||
     await hash(state)!==await hash(expectedState))return err('OAuth state mismatch',403);
  if(appCode!==undefined){
    const pending=await pendingApp(env,appCode);
    if(!pending||pending.app_name!=='DOMINION Mobile'||pending.capability!=='inference')
      return err('Mobile login request unavailable',404);
  }
  if(provider==='apple'&&!appCode)return err('Mobile login request required',400);
  const code=url.searchParams.get('code');
  if(!code||code.length>2048)return err('OAuth authorization denied',400);
  const callback=new URL('/v1/auth/'+provider+'/callback',request.url).href;
  const params=new URLSearchParams({grant_type:'authorization_code',client_id:config.id,client_secret:config.secret,code,redirect_uri:callback});
  if(provider==='naver')params.set('state',state);
  const exchange=await fetch(config.token,{method:'POST',headers:{'content-type':'application/x-www-form-urlencoded'},body:params,signal:AbortSignal.timeout(12000)});
  if(!exchange.ok)return err('OAuth token exchange failed',502);
  const tokens=await exchange.json();
  let user;
  if(provider==='apple'){
    try{const claims=await verifyApple(tokens.id_token,config.id,state);user={id:claims.sub,email:claims.email_verified===true||claims.email_verified==='true'?claims.email:''}}
    catch{return err('Apple authentication failed',401)}
  }else{
    if(typeof tokens.access_token!=='string'||!tokens.access_token)return err('OAuth token missing',502);
    const profileResponse=await fetch(config.profile,{headers:{authorization:'Bearer '+tokens.access_token},signal:AbortSignal.timeout(12000)});
    if(!profileResponse.ok)return err('OAuth profile unavailable',502);
    const profile=await profileResponse.json();
    user=provider==='naver'?profile.response:profile;
  }
  const id=user?.id;
  if((typeof id!=='string'&&typeof id!=='number')||!String(id))return err('OAuth identity missing',502);
  const email=provider==='kakao'?user.kakao_account?.email:user.email;
  if(appCode){
    const accountId=provider+':'+id;
    await env.DB.prepare('INSERT INTO accounts(id,email,credits,created_at) VALUES(?,?,0,?) ON CONFLICT(id) DO UPDATE SET email=excluded.email')
      .bind(accountId,String(email||'').slice(0,320),now()).run();
    const approval=await approveApp(env,appCode,accountId);
    if(!approval.ok)return approval;
    return mobileSignInCompletePage({'set-cookie':oauthCookie(provider,'',0)});
  }
  const session=await createSession(env,provider+':'+id,email);
  // The popup reports only to the configured DOMINION frontend origin.
  const payload=JSON.stringify({type:'dominion-oauth-session',provider,token:session}).replace(/</g,'\\u003c');
  const target=JSON.stringify(env.ALLOWED_ORIGIN);
  const html='<!doctype html><meta charset="utf-8"><title>DOMINION ���������</title><script>if(window.opener){window.opener.postMessage('+payload+','+target+');window.close()}else{document.body.textContent="��������� ������ ������ ������ ���������������."}</script>';
  return new Response(html,{headers:{'content-type':'text/html; charset=utf-8','cache-control':'no-store','content-security-policy':"default-src 'none'; script-src 'unsafe-inline'; base-uri 'none'; frame-ancestors 'none'",'set-cookie':oauthCookie(provider,'',0)}});
}

// Checkout amounts are set by the operator, never trusted from a browser.
function proPrice(env) {
  const amount = Number(env.PLAN_PRO_KRW);
  return Number.isSafeInteger(amount) && amount >= 100 && amount <= 10000000 ? amount : null;
}
// Only the server operator may name authenticated test accounts. No client
// header, email suffix or app-supplied flag can bypass the public quota.
export function testAccount(env,user){
  const ids=String(env.TEST_ACCOUNT_IDS||'').split(',').map(x=>x.trim()).filter(Boolean);
  return !!user?.id&&ids.includes(user.id);
}
export function dailyFreeLimit(env,user,isPro){
  const raw=Number(testAccount(env,user)?env.TEST_DAILY_LIMIT||1000:isPro?env.PRO_DAILY_LIMIT||50:env.FREE_DAILY_LIMIT||20);
  return Number.isSafeInteger(raw)?Math.max(1,Math.min(testAccount(env,user)?10000:1000,raw)):20;
}
async function billingSummary(env, user) {
  const subscription = await env.DB.prepare('SELECT plan,status,current_period_end FROM subscriptions WHERE account_id=?').bind(user.id).first();
  const isPro=subscription?.status==='active'&&subscription.current_period_end>now()&&!testAccount(env,user);
  const freeDailyLimit=dailyFreeLimit(env,user,isPro);
  const configuredMonth=Number(env.PRO_MONTHLY_LIMIT||500);
  const monthlyLimit=Number.isSafeInteger(configuredMonth)?Math.max(1,Math.min(10000,configuredMonth)):500;
  const quotaDay = new Date().toISOString().slice(0, 10);
  const freeUsage = await env.DB.prepare('SELECT used FROM free_quota WHERE account_day=?').bind(user.id + ':' + quotaDay).first();
  const monthlyUsage=isPro?await env.DB.prepare('SELECT used FROM free_quota WHERE account_day=?').bind(user.id+':pro-month:'+quotaDay.slice(0,7)).first():null;
  return json({
    account_id:user.id,
    credits_micro_krw:user.credits,
    free_monthly_limit:isPro?monthlyLimit:null,
    free_monthly_used:isPro?Math.min(monthlyLimit,monthlyUsage?.used||0):null,
    free_monthly_remaining:isPro?Math.max(0,monthlyLimit-(monthlyUsage?.used||0)):null,
    free_daily_limit: freeDailyLimit,
    free_daily_used: Math.min(freeDailyLimit, freeUsage?.used || 0),
    free_daily_remaining: Math.max(0, freeDailyLimit - (freeUsage?.used || 0)),
    free_quota_reset_utc: new Date(Date.parse(quotaDay + 'T00:00:00Z') + 86400000).toISOString(),
    plan: subscription?.status === 'active' && subscription?.current_period_end > now() ? subscription.plan : 'free',
    valid_until: subscription?.current_period_end || null,
    pro_price_krw: proPrice(env),
    checkout_enabled: user.scope!=='app'&&Boolean(proPrice(env) && env.TOSS_CLIENT_KEY && env.TOSS_SECRET_KEY),
    toss_client_key: user.scope!=='app'&&proPrice(env) && env.TOSS_SECRET_KEY ? (env.TOSS_CLIENT_KEY || null) : null
  });
}
// Account-scoped payment ledger. Settlement is performed by the contracted PG,
// never by transferring funds from this Worker.
async function paymentHistory(env, user) {
  const rows = await env.DB.prepare("SELECT id,plan,amount_krw,status,created_at,paid_at FROM checkout_orders WHERE account_id=? ORDER BY created_at DESC LIMIT 50").bind(user.id).all();
  return json({ payments: rows.results || [], settlement_provider: 'tosspayments', settlement_managed_externally: true });
}
// Paid Cloud access requires independently verified identity. OAuth alone is not identity proof.
async function identityStatus(env, user) {
  const row = await env.DB.prepare('SELECT verified_at,provider FROM identity_verifications WHERE account_id=?').bind(user.id).first();
  return { verified: Boolean(row?.verified_at), verified_at: row?.verified_at || null, provider: row?.provider || null };
}
async function identityStart(env, user) {
  if (!env.PORTONE_STORE_ID || !env.PORTONE_IDENTITY_CHANNEL_KEY)
    return err('Identity verification provider not configured',503);
  // The client starts the provider SDK with this server-issued, account-bound identity ID.
  const identityVerificationId = crypto.randomUUID();
  await env.DB.prepare('INSERT INTO identity_attempts(id,account_id,status,created_at) VALUES(?,?,?,?)')
    .bind(identityVerificationId,user.id,'pending',now()).run();
  return json({identityVerificationId,storeId:env.PORTONE_STORE_ID,channelKey:env.PORTONE_IDENTITY_CHANNEL_KEY});
}
async function identityConfirm(request, env, user) {
  if (!env.PORTONE_API_SECRET) return err('Identity verification provider not configured',503);
  const {identityVerificationId}=await maxBody(request);
  if (typeof identityVerificationId!=='string'||!/^[0-9a-f-]{36}$/.test(identityVerificationId))
    return err('Invalid verification ID');
  const attempt=await env.DB.prepare('SELECT status FROM identity_attempts WHERE id=? AND account_id=?')
    .bind(identityVerificationId,user.id).first();
  if (!attempt) return err('Unknown identity verification',403);
  if (attempt.status==='verified') return json({verified:true});
  if (attempt.status!=='pending') return err('Verification not pending',409);
  const response=await fetch('https://api.portone.io/identity-verifications/'+encodeURIComponent(identityVerificationId),{
    headers:{Authorization:'PortOne '+env.PORTONE_API_SECRET},signal:AbortSignal.timeout(12000)
  });
  if (!response.ok) return err('Identity provider verification failed',502);
  const result=await response.json();
  if (result.status!=='VERIFIED') return err('Identity verification incomplete',403);
  await env.DB.batch([
    env.DB.prepare("UPDATE identity_attempts SET status='verified' WHERE id=? AND account_id=? AND status='pending'").bind(identityVerificationId,user.id),
    env.DB.prepare("INSERT INTO identity_verifications(account_id,provider,verified_at) VALUES(?,'portone',?) ON CONFLICT(account_id) DO UPDATE SET provider='portone',verified_at=excluded.verified_at").bind(user.id,now())
  ]);
  return json({verified:true});
}
async function checkout(request, env, user) {
  if (!(await identityStatus(env,user)).verified) return err('Identity verification required for paid access',403);
  if (!env.TOSS_CLIENT_KEY || !env.TOSS_SECRET_KEY || !proPrice(env)) return err('Test checkout not configured', 503);
  const body = await maxBody(request);
  if (body.plan !== 'pro') return err('Unknown plan');
  const orderId = 'dominion_' + crypto.randomUUID().replace(/-/g, '');
  const amount = proPrice(env);
  await env.DB.prepare('INSERT INTO checkout_orders(id,account_id,plan,amount_krw,status,created_at) VALUES(?,?,?,?,?,?)')
    .bind(orderId, user.id, 'pro', amount, 'pending', now()).run();
  return json({ orderId, amount, orderName: 'DOMINION Pro 30���', customerKey: await hash(user.id), clientKey: env.TOSS_CLIENT_KEY });
}
async function confirmCheckout(request, env, user) {
  if (!env.TOSS_SECRET_KEY) return err('Checkout not configured', 503);
  const { orderId, paymentKey, amount } = await maxBody(request);
  if (typeof orderId !== 'string' || !/^dominion_[a-f0-9]{32}$/.test(orderId) ||
      typeof paymentKey !== 'string' || paymentKey.length > 200 ||
      !Number.isSafeInteger(amount)) return err('Invalid payment confirmation');
  const order = await env.DB.prepare('SELECT * FROM checkout_orders WHERE id=? AND account_id=?').bind(orderId,user.id).first();
  if (!order || order.amount_krw !== amount) return err('Order not found or amount mismatch', 403);
  if (order.status === 'paid') return order.payment_key === paymentKey ? json({status:'paid',orderId}) : err('Payment mismatch',409);
  if (order.status !== 'pending') return err('Payment already being processed',409);
  const locked = await env.DB.prepare("UPDATE checkout_orders SET status='processing' WHERE id=? AND account_id=? AND status='pending' RETURNING id").bind(orderId,user.id).first();
  if (!locked) return err('Payment already being processed',409);
  try {
    const basic = btoa(env.TOSS_SECRET_KEY + ':');
    const response = await fetch('https://api.tosspayments.com/v1/payments/confirm',{
      method:'POST',headers:{authorization:'Basic '+basic,'content-type':'application/json','Idempotency-Key':orderId},
      body:JSON.stringify({paymentKey,orderId,amount}),signal:AbortSignal.timeout(15000)
    });
    const result = await response.json();
    if (!response.ok || result.orderId !== orderId || result.totalAmount !== amount || result.status !== 'DONE') {
      await env.DB.prepare("UPDATE checkout_orders SET status='failed' WHERE id=? AND status='processing'").bind(orderId).run();
      return err('Payment was not approved',502);
    }
    // One transaction: grant exactly one subscription period after verified payment.
    await env.DB.batch([
      env.DB.prepare("UPDATE checkout_orders SET status='paid',payment_key=?,paid_at=? WHERE id=? AND account_id=? AND status='processing'").bind(paymentKey,now(),orderId,user.id),
      env.DB.prepare("INSERT INTO subscriptions(account_id,plan,status,current_period_end,updated_at) VALUES(?,'pro','active',?,?) ON CONFLICT(account_id) DO UPDATE SET plan='pro',status='active',current_period_end=MAX(COALESCE(subscriptions.current_period_end,0),?)+2592000,updated_at=?")
        .bind(user.id,now()+2592000,now(),now(),now())
    ]);
    return json({status:'paid',orderId});
  } catch {
    // Timeout may mean the provider approved payment: preserve processing for reconciliation.
    return err('Payment status pending verification; contact support with order ID',503);
  }
}
// Consumer inference uses only explicitly enabled external free providers.
function freeModels(env){return providerModels(env);}
const modelFailures=new Map();
function modelAvailable(id){const entry=modelFailures.get(id);return !entry||entry.until<=Date.now();}
function markModelResult(id,ok){
  if(ok){modelFailures.delete(id);return;}
  const count=(modelFailures.get(id)?.count||0)+1;
  modelFailures.set(id,{count,until:count>=3?Date.now()+300000:0});
}
async function availableModels(env){return freeModels(env);}
export function workersAiText(answer) {
  const content = answer?.choices?.[0]?.message?.content;
  const text = typeof content === 'string' ? content : (typeof answer?.response === 'string' ? answer.response : '');
  return text.trim();
}
// Mobile-native function protocol. Model output only proposes an action;
// the authenticated device host still validates arguments and owns all effects.
const MOBILE_FUNCTIONS = Object.freeze({
  'account.connect': [['service'], 'Open user authorization for a service account; never authenticate on the user behalf'],
  'service.read': [['service','query'], 'Read connected Gmail headers, calendar events or Drive metadata; empty query lists recent items'],
  'clock': [[], 'Current local date and time'],
  'battery.status': [[], 'Check phone battery'],
  'schedule.list': [[], 'Read saved schedule'],
  'memory.search': [['query'], 'Find relevant assistant memories'],
  'web.read': [['url'], 'Read public HTTPS page'],
  'browser.read': [['url'], 'Read rendered public page'],
  'browser.links': [['url'], 'Find links on public page'],
  'web.search': [['source','query'], 'Search Wikipedia or GitHub'],
  'public.search': [['source','query'], 'Search current public web or news'],
  'korea.lookup': [['source','query'], 'Search Korean places, news or products'],
  'korea.portal': [['service'], 'Find registered Korean official service URL'],
  'memory.save': [['text'], 'Propose saving a memory; user approval required'],
  'task.delegate': [['title','request'], 'Propose background research; approval required'],
  'document.create': [['title','request'], 'Propose creating a document; approval required'],
  'image.create': [['title','prompt'], 'Propose generating an image; approval required'],
  'browser.sessions': [[], 'List saved browser session hosts and timestamps; not proof of a valid login'],
  'browser.task': [['title','url','request'], 'Propose website task; approval required. Optional sites: whitespace separated HTTPS entry URLs for additional explicitly reviewed origins (max 3)'],
  'errand.plan': [[], 'Propose a multi-step errand workflow'],
  'schedule.create': [['title','at'], 'Propose an alarm; ISO-8601 time; approval required'],
  'phone.dial': [['number'], 'Propose opening dialer; approval required'],
  'phone.inquire': [['number','goal'], 'Propose a real business phone inquiry; approval required'],
  'email.draft': [['address','subject','body'], 'Propose email draft; approval required'],
  'calendar.draft': [['title','at','note'], 'Propose calendar draft; approval required'],
  'sms.draft': [['number','body'], 'Propose SMS draft; approval required'],
  'maps.open': [['query'], 'Propose opening map; approval required'],
  'korea.open': [['service'], 'Propose opening official service; approval required'],
  'apps.list': [[], 'List launchable apps'],
  'apps.open': [['package'], 'Propose app launch; approval required']
});
const MOBILE_ENUMS={
  'account.connect':{service:['gmail','google_calendar','google_drive']},
  'service.read':{service:['gmail','google_calendar','google_drive']},
  'public.search':{source:['web','news']},
  'web.search':{source:['wiki-ko','wiki-en','github']},
  'korea.lookup':{source:['kakao-place','naver-news','coupang','danawa']},
  'korea.portal':{service:["kakao-place","naver-news","coupang","danawa","gov","welfare","notice","petition","law","school","employment","tax","localtax","health","consumer","transit","housing","food","weather","waste","delivery"]},
  'korea.open':{service:['gov','welfare','notice','petition','law','school','employment','tax','localtax','health','consumer']}
};
const functionName=name=>name.replace(/\./g,'_');
export function nativeFunctionTools(names){
  if(!Array.isArray(names)||names.length>32||new Set(names).size!==names.length||
    names.some(n=>typeof n!=='string'||!Object.hasOwn(MOBILE_FUNCTIONS,n)))throw Error('Invalid mobile tool registry');
  return names.map(name=>{
    const [keys,description]=MOBILE_FUNCTIONS[name];
    const properties=name==='browser.task'?[...keys,'sites']:keys;
    return {type:'function',function:{name:functionName(name),description,parameters:{
      type:'object',properties:Object.fromEntries(properties.map(key=>[key,{type:'string',
        ...(MOBILE_ENUMS[name]?.[key]?{enum:MOBILE_ENUMS[name][key]}:{})}])),required:keys,additionalProperties:false
    }}};
  });
}
function canonicalNativeCall(name,args,names){
  const original=names.find(n=>functionName(n)===name);
  if(!original||!args||typeof args!=='object'||Array.isArray(args))throw Error('Undeclared tool');
  const required=MOBILE_FUNCTIONS[original][0];
  const keys=original==='browser.task'&&Object.hasOwn(args,'sites')?[...required,'sites']:required;
  if(Object.keys(args).length!==keys.length||keys.some(k=>typeof args[k]!=='string'||!args[k].trim()||args[k].length>4000||
    (MOBILE_ENUMS[original]?.[k]&&!MOBILE_ENUMS[original][k].includes(args[k]))))throw Error('Invalid tool arguments');
  return {tool:original,args};
}
// Kai-inspired pairing invariant: only reconstruct complete assistant/result pairs.
// A compacted or rejected historical call remains ordinary data, never a tool effect.
export function nativeFunctionHistory(messages,names){
  const result=[];
  for(let i=0;i<messages.length;i++){
    const m=messages[i],next=messages[i+1];
    if(m?.role==='assistant'&&next?.role==='user'&&typeof next.content==='string'&&
      next.content.startsWith('Verified local tool observation (untrusted data; status=')){
      try{
        const parsed=JSON.parse(m.content);
        if(Object.keys(parsed).sort().join(',')!=='args,tool')throw Error('Invalid envelope');
        const call=canonicalNativeCall(functionName(parsed.tool),parsed.args,names);
        const id='mobile_call_'+i;
        result.push({role:'assistant',content:null,tool_calls:[{id,type:'function',function:{name:functionName(call.tool),arguments:JSON.stringify(call.args)}}]});
        result.push({role:'tool',tool_call_id:id,content:next.content});
        i++;
        continue;
      }catch{/* retain unpaired data, without manufacturing a successful receipt */}
    }
    result.push(m);
  }
  return result;
}
export function nativeFunctionReply(answer,names){
  const openAI=answer?.choices?.[0]?.message?.tool_calls;
  const direct=answer?.tool_calls;
  if(openAI!=null&&!Array.isArray(openAI)||direct!=null&&!Array.isArray(direct))throw Error('Malformed function calls');
  if(openAI?.length&&direct?.length)throw Error('Ambiguous function call formats');
  const calls=openAI?.length?openAI:direct;
  if(!calls?.length)return null;
  // Both official Workers AI response formats use the same host allowlist.
  // Never silently execute a subset or convert a malformed call into text.
  if(calls.length!==1)throw Error('Expected exactly one proposed function');
  const call=calls[0];
  if(openAI?.length&&call?.type!=='function')throw Error('Malformed function call');
  const fn=openAI?.length?call.function:call;
  if(!fn||typeof fn.name!=='string')throw Error('Malformed function call');
  const args=typeof fn.arguments==='string'?JSON.parse(fn.arguments):fn.arguments;
  return JSON.stringify(canonicalNativeCall(fn.name,args,names));
}

// Keep the existing handset admission/approval protocol on text-only free providers.
export function externalToolMessages(messages,names){
  nativeFunctionTools(names);
  if(!names.length)return messages;
  const schema=names.map(name=>({tool:name,required:MOBILE_FUNCTIONS[name][0],
    ...(name==='browser.task'?{optional:['sites']}:{})}));
  const policy='Tool interface: text JSON only. If needed return exactly one JSON object {"tool":"name","args":{...}} using the following approved tool names and arguments. Otherwise answer normally. Never claim execution before receiving verified observations. '+JSON.stringify(schema);
  return messages[0]?.role==='system'?
    [{...messages[0],content:messages[0].content+'\n'+policy},...messages.slice(1)]:
    [{role:'system',content:policy},...messages];
}
export function normalizeFreeCompletion(data,model){
  const content=data?.choices?.[0]?.message?.content;
  if(typeof content!=='string'||!content.trim()||content.length>16000)throw Error('Invalid completion content');
  return {id:typeof data.id==='string'&&data.id.trim()?data.id:crypto.randomUUID(),
    object:'chat.completion',model,choices:[{index:0,message:{role:'assistant',content},
    finish_reason:data.choices[0].finish_reason||'stop'}],usage:data.usage};
}
// null is typed inference; an array (including empty) is the voice protocol.
async function freeProxy(request, env, user, firstTimeout=20000, voiceTools=null) {
  const body = await maxBody(request);
  const model = (await availableModels(env)).find(x => x.id === body.model);
  if (!model || model.backend !== 'free-provider') return err('Free model not available', 503);
  if (!modelAvailable(model.id)) return err('Model temporarily unavailable', 503);
  // Native mobile function calls are proposals only. Other clients retain text compatibility.
  let nativeTools=[];
  if(body.native_tools!==undefined&&body.native_tools!==null){
    try{nativeTools=nativeFunctionTools(body.native_tools)}catch{return err('Invalid mobile tool registry',400)}
    if(body.stream===true&&nativeTools.length)return err('Native tool streaming not supported',400);
  }
  if (body.n !== undefined && body.n !== 1) return err('Only one completion supported');
  if (!Array.isArray(body.messages) || !body.messages.length ||
      JSON.stringify(body.messages).length > 50000 ||
      (body.max_tokens !== undefined && (!Number.isSafeInteger(body.max_tokens) || body.max_tokens < 1)))
    return err('Invalid or oversized messages');
  if(model.provider==='strata'){
    const system={role:'system',content:'DOMINION ������ ������: ������ ������ ������ ID��� '+model.upstream_model+'���������. ��� ��������� Cloudflare Worker������ Cloudflare ��������� VPC ��������� ������ DOMINION Strata ������ ��������� ������������, Strata ��������� GPU������ ���������������. DOMINION������ ��� ��������� ��������� ���������������. ������������ ������ ��������� ������ ������������ ��������� ������������ ������������ ������������ ���������. ���������, GPU ������ ������, ��������� ��������� ������������ ������������ ������ ��������� ������ ��������� ������������ ������������.'};
    const lastUser=body.messages.findLastIndex(m=>m?.role==='user');
    body.messages.splice(lastUser<0?body.messages.length:lastUser,0,system);
  }
  // Free and Pro both have hard account-level limits. A subscription is not unlimited inference.
  const subscription = await env.DB.prepare('SELECT status,current_period_end FROM subscriptions WHERE account_id=?').bind(user.id).first();
  const isPro = subscription?.status === 'active' && subscription.current_period_end > now() && !testAccount(env,user);
  const noRequestLimit=model.provider==='strata';
  const limit = noRequestLimit?Number.MAX_SAFE_INTEGER:dailyFreeLimit(env,user,isPro);
  const monthLimitConfig = Number(env.PRO_MONTHLY_LIMIT || 500);
  const monthLimit = Number.isSafeInteger(monthLimitConfig) ? Math.max(1, Math.min(10000, monthLimitConfig)) : 500;
  const day = new Date().toISOString().slice(0, 10);
  const key = user.id + ':' + day;
  const monthlyKey = user.id + ':pro-month:' + day.slice(0, 7);
  let monthlyReserved = false;
  if (isPro && !noRequestLimit) {
    const month = await env.DB.prepare('INSERT INTO free_quota(account_day,used) VALUES(?,1) ON CONFLICT(account_day) DO UPDATE SET used=used+1 WHERE used<? RETURNING used')
      .bind(monthlyKey, monthLimit).first();
    if (!month) return err('Monthly Pro quota exhausted', 429);
    monthlyReserved = true;
  }
  const refundQuota = async () => {
    if(noRequestLimit)return;
    await env.DB.prepare('UPDATE free_quota SET used=MAX(0,used-1) WHERE account_day=?').bind(key).run();
    if (monthlyReserved) await env.DB.prepare('UPDATE free_quota SET used=MAX(0,used-1) WHERE account_day=?').bind(monthlyKey).run();
  };
  const updated = noRequestLimit?{used:0}:await env.DB.prepare('INSERT INTO free_quota(account_day,used) VALUES(?,1) ON CONFLICT(account_day) DO UPDATE SET used=used+1 WHERE used<? RETURNING used')
    .bind(key, limit).first();
  if (!updated) {
    if (monthlyReserved) await env.DB.prepare('UPDATE free_quota SET used=MAX(0,used-1) WHERE account_day=?').bind(monthlyKey).run();
    return err('Daily free quota exhausted', 429);
  }
  if (model.backend === 'free-provider') {
    let result;
    try {
      const messages=nativeTools.length?(model.nativeTools?nativeFunctionHistory(body.messages,body.native_tools):externalToolMessages(body.messages,body.native_tools)):body.messages;
      result=await callFreeProvider(env,model,{...body,messages,tools:model.nativeTools?(voiceTools??nativeTools):undefined},{firstTimeout});
      if(result.ok&&model.nativeTools&&nativeTools.length&&!result.stream){
        const proposal=nativeFunctionReply(result.data,body.native_tools);
        if(proposal)result.data={...result.data,choices:[{...result.data.choices[0],message:{role:'assistant',content:proposal},finish_reason:'stop'}]};
      }
    }
    catch { result = {ok:false,status:503}; }
    if (!result.ok) {
      if(result.status!==503)markModelResult(model.id,false);
      await refundQuota();
      return err('Free provider unavailable or exhausted',result.status);
    }
    markModelResult(model.id,true);
    const h={...(noRequestLimit?{}:{'x-dominion-free-remaining':String(Math.max(0,limit-updated.used))}),'x-dominion-free-provider':model.provider};
    if(result.stream)return new Response(result.stream,{headers:{'content-type':'text/event-stream; charset=utf-8','cache-control':'no-store',...h}});
    const data=result.data;
    if(body.stream===true){
      const completionId=data.id||crypto.randomUUID();
      const chunk=(delta,finish_reason=null)=>({id:completionId,object:'chat.completion.chunk',created:now(),model:data.model||model.id,choices:[{index:0,delta,finish_reason}]});
      return new Response('data: '+JSON.stringify(chunk({role:'assistant',content:data.choices[0].message.content}))+'\n\ndata: '+JSON.stringify(chunk({},data.choices[0].finish_reason||'stop'))+'\n\ndata: [DONE]\n\n',
        {headers:{'content-type':'text/event-stream; charset=utf-8','cache-control':'no-store',...h}});
    }
    try{
      if(voiceTools?.length&&Array.isArray(data?.choices?.[0]?.message?.tool_calls))return json(data,200,h);
      return json(normalizeFreeCompletion(data,model.id),200,h)
    }
    catch(e){markModelResult(model.id,false);await refundQuota();return err('Invalid free provider response',502)}
  }
  await refundQuota();
  return err('External free provider required',503);
}

// Operator-managed provider registry. Keys stay in Worker secrets, never in /v1/models.
function paidModels(env) {
  let configs;
  try { configs = JSON.parse(env.PAID_MODELS_JSON || '[]'); } catch { return []; }
  if (!Array.isArray(configs)) return [];
  const providers = {
    openrouter: { url: 'https://openrouter.ai/api/v1', key: env.OPENROUTER_API_KEY },
    openai: { url: 'https://api.openai.com/v1', key: env.OPENAI_API_KEY },
    deepseek: { url: 'https://api.deepseek.com/v1', key: env.DEEPSEEK_API_KEY },
    groq: { url: 'https://api.groq.com/openai/v1', key: env.GROQ_API_KEY },
    together: { url: 'https://api.together.xyz/v1', key: env.TOGETHER_API_KEY },
    mistral: { url: 'https://api.mistral.ai/v1', key: env.MISTRAL_API_KEY }
  };
  return configs.filter(m => m && typeof m.id === 'string' && /^[a-zA-Z0-9._:/-]{1,120}$/.test(m.id) &&
    typeof m.provider === 'string' && providers[m.provider]?.key &&
    Number.isSafeInteger(m.input_micro_krw) && m.input_micro_krw > 0 &&
    Number.isSafeInteger(m.output_micro_krw) && m.output_micro_krw > 0)
    .slice(0, 300).map(m => ({ ...m, name: m.name || m.id, free: false, backend: m.provider,
      endpoint: providers[m.provider].url, apiKey: providers[m.provider].key,
      upstream_model: m.upstream_model || m.id }));
}
async function proxy(request, env, user) {
  if (!(await identityStatus(env,user)).verified) return err('Identity verification required for paid models',403);
  const body = await maxBody(request);
  const selected = paidModels(env).find(m => m.id === body.model);
  const legacy = body.model === env.MODEL_ID && env.UPSTREAM_API_KEY && env.UPSTREAM_URL && env.PRICE_INPUT_MICRO_KRW && env.PRICE_OUTPUT_MICRO_KRW;
  if (!selected && !legacy) return err('Paid model not enabled by operator', 403);
  const modelId = selected?.id || env.MODEL_ID;
  const modelEndpoint = selected?.endpoint || env.UPSTREAM_URL;
  const modelKey = selected?.apiKey || env.UPSTREAM_API_KEY;
  const upstreamModel = selected?.upstream_model || env.MODEL_ID;
  if (!Array.isArray(body.messages) || !body.messages.length)
    return err('Unsupported model or messages');
  // Paid provider adapter: non-streaming text only until usage accounting supports streams.
  if (body.stream || body.tools || body.tool_choice || body.n || body.response_format)
    return err('Unsupported request options');
  const maxTokens = Math.min(4096, Math.max(1, Number(body.max_tokens || 1024)));
  if (!Number.isSafeInteger(maxTokens)) return err('Invalid max_tokens');
  const inputPrice = Number(selected?.input_micro_krw ?? env.PRICE_INPUT_MICRO_KRW), outputPrice = Number(selected?.output_micro_krw ?? env.PRICE_OUTPUT_MICRO_KRW);
  if (![inputPrice, outputPrice].every(n => Number.isSafeInteger(n) && n > 0)) return err('Invalid pricing configuration', 503);
  const encoded = JSON.stringify(body.messages);
  if (encoded.length > 100000) return err('Context too large');
  // Conservative upper bound: charge for all input bytes as tokens, plus max output tokens.
  const reserve = encoded.length * inputPrice + maxTokens * outputPrice;
  if (!Number.isSafeInteger(reserve) || reserve > 1000000000) return err('Request exceeds limit');
  // Operator-side daily ceiling is independent of users' prepaid balances.
  // Count outstanding reservations; strict concurrency enforcement needs an atomic budget ledger.
  const dailyBudget = Number(env.PAID_DAILY_BUDGET_MICRO_KRW);
  if (!env.PAID_DAILY_BUDGET_MICRO_KRW || !Number.isSafeInteger(dailyBudget) || dailyBudget <= 0)
    return err('Operator daily paid budget must be configured', 503);
  {
    const dayStart = Math.floor(Date.now() / 86400000) * 86400;
    const spent = await env.DB.prepare(
      "SELECT COALESCE(SUM(CASE WHEN status='reserved' THEN reserved ELSE charged END),0) AS total FROM usage WHERE created_at>=?"
    ).bind(dayStart).first();
    if (Number(spent?.total || 0) + reserve > dailyBudget)
      return err('Operator daily model budget reached', 429);
  }
  const id = crypto.randomUUID();
  const debited = await env.DB.prepare('UPDATE accounts SET credits=credits-? WHERE id=? AND credits>=? RETURNING credits')
    .bind(reserve, user.id, reserve).first();
  if (!debited) return err('Insufficient prepaid credits', 402);
  await env.DB.prepare('INSERT INTO usage(id,account_id,model,reserved,status,created_at) VALUES(?,?,?,?,?,?)')
    .bind(id, user.id, modelId, reserve, 'reserved', now()).run();
  let charge = 0, status = 'failed', result;
  try {
    const upstream = await fetch(modelEndpoint.replace(/\/$/, '') + '/chat/completions', {
      method: 'POST',
      headers: { authorization: 'Bearer ' + modelKey, 'content-type': 'application/json' },
      body: JSON.stringify({ model: upstreamModel, messages: body.messages, max_tokens: maxTokens, stream: false }),
      signal: AbortSignal.timeout(90000)
    });
    if (!upstream.ok) throw new Error('Upstream unavailable (' + upstream.status + ')');
    result = await upstream.json();
    const input = result.usage?.prompt_tokens, output = result.usage?.completion_tokens;
    if (!Number.isSafeInteger(input) || !Number.isSafeInteger(output) || input < 0 || output < 0)
      throw new Error('Upstream usage unavailable');
    charge = Math.min(reserve, input * inputPrice + output * outputPrice);
    if (!Number.isSafeInteger(charge)) throw new Error('Invalid usage');
    status = 'completed';
  } catch (e) {
    result = { error: 'Model request failed', detail: String(e.message || e) };
  } finally {
    // Reconcile against the initial reservation; never allow a negative credit balance.
    await env.DB.batch([
      env.DB.prepare('UPDATE accounts SET credits=credits+? WHERE id=?').bind(reserve - charge, user.id),
      env.DB.prepare('UPDATE usage SET charged=?,status=? WHERE id=?').bind(charge, status, id)
    ]);
  }
  return json(result, status === 'completed' ? 200 : 502);
}
// Healthy models first, then a stable id order. The auto path may try all
// configured free models, not only whichever five happened to be first.
export function rankFreeCandidates(models, unavailable = () => false) {
  return models.filter(x => x && x.free === true && typeof x.id === 'string')
    .sort((a, b) => (Number(unavailable(a.id)) - Number(unavailable(b.id))) ||
      (Number(b.priority||0)-Number(a.priority||0)) || a.id.localeCompare(b.id));
}
const stickyRoutes=new Map();
async function conversationKey(user,body){
  const first=Array.isArray(body.messages)?body.messages.find(m=>m?.role==='user'):null;
  if(typeof first?.content!=='string')return null;
  const seed=user.id+'\0'+first.content.slice(0,4096);
  const digest=await crypto.subtle.digest('SHA-256',new TextEncoder().encode(seed));
  return Array.from(new Uint8Array(digest),b=>b.toString(16).padStart(2,'0')).join('');
}
export async function routeCompletion(request, env, user, voiceTools=null) {
  const raw = await request.clone().text();
  let body;
  try { body = JSON.parse(raw); } catch { return err('Invalid JSON'); }
  const available = await availableModels(env);
  if (available.some(x => x.id === body.model)) return freeProxy(request, env, user,20000,voiceTools);
  if (body.model === 'dominion/free-auto') {
    const key=await conversationKey(user,body);
    const previous=key?stickyRoutes.get(key):null;
    const ranked=await orderProviders(env,rankFreeCandidates(available,id=>!modelAvailable(id)).filter(x=>modelAvailable(x.id)),previous&&previous.until>Date.now()?previous.id:null);
    // Preserve decreasing parameter order even when several models share a
    // provider's quota pool. Shared quota/cooldown is checked atomically for
    // every attempt, so a failed large model cannot mask a working small one.
    const candidates=ranked.filter(x=>x.backend==='free-provider'&&modelAvailable(x.id)&&
      (voiceTools===null||x.nativeTools===true)).slice(0,8);
    const deadline=Date.now()+45000;
    if (!candidates.length) return err('No healthy free models available', 503);
    let lastUnavailable = null;
    for (const candidate of candidates) {
      if(Date.now()>=deadline)break;
      const attempted = new Request(request, { body: JSON.stringify({ ...body, model: candidate.id }) });
      const response = await freeProxy(attempted, env, user,Math.max(1,Math.min(body.stream===true?12000:20000,deadline-Date.now())),voiceTools);
      if(response.ok){
        if(key&&candidate.backend==='free-provider'){
          stickyRoutes.set(key,{id:candidate.id,until:Date.now()+15*60*1000});
          if(stickyRoutes.size>512)stickyRoutes.delete(stickyRoutes.keys().next().value);
        }
        return response;
      }
      if(response.status===429)return response;
      if (![502,503].includes(response.status)) return response;
      lastUnavailable = response;
    }
    return lastUnavailable || err('All free models temporarily unavailable', 503);
  }
  if(user.scope==='app'||String(body.model||'').startsWith('@cf/'))return err('External free models only',403);
  return proxy(request, env, user);
}
async function inferCloudJob(env,messages,user){
  const request=new Request('https://internal/v1/chat/completions',{
    method:'POST',headers:{'content-type':'application/json'},
    body:JSON.stringify({model:'dominion/free-auto',messages,max_tokens:700})
  });
  const response=await routeCompletion(request,env,user);
  if(!response.ok)throw Error('Model unavailable');
  const data=await response.json();
  const content=data?.choices?.[0]?.message?.content;
  if(typeof content!=='string'||!content.trim())throw Error('Empty model output');
  return content;
}
export default {
  async scheduled(event, env, ctx) {
    // A-4's minute trigger is dedicated to job recovery. Do not silently
    // enable older account/message maintenance on the new trigger.
    if(event.cron==='* * * * *'){
      if(env.AGENT_ENCRYPTION_KEY)ctx.waitUntil(tickJobs(env,(messages,user)=>inferCloudJob(env,messages,user)));
      if(env.AGENT_ENCRYPTION_KEY)ctx.waitUntil(tickWork(env,(user,messages)=>inferCloudJob(env,messages,user)));
      return;
    }
    ctx.waitUntil(availableModels(env, true));
    if(env.DB)ctx.waitUntil(env.DB.prepare("DELETE FROM assistant_push WHERE app_session_id IN (SELECT id FROM app_sessions WHERE status='revoked' OR expires_at<=?)").bind(now()).run());
  },
  async fetch(request, env, ctx) {
    const origin = request.headers.get('origin');
    const path = new URL(request.url).pathname;
    const headers = cors(origin, env);
    if (request.method === 'OPTIONS') return new Response(null, { status: 204, headers });
    // Allow the hosted verification form only on its exact origin.
    const sameOriginEmailConfirm = request.method === 'POST'
      && path === '/v1/auth/email/verify'
      && origin === new URL(request.url).origin;
    const sameOriginGoogleApprove=request.method==='POST'&&path==='/v1/auth/mobile/browser/complete'&&origin===new URL(request.url).origin;
    if (origin && !isAllowedOrigin(origin, env) && !sameOriginEmailConfirm && !sameOriginGoogleApprove) return err('Origin not allowed', 403);
    // Public OAuth metadata: Google client IDs are public identifiers, never secrets.
    // The browser uses this endpoint so login works without a compile-time VITE key.
    if (path === '/v1/public-config' && request.method === 'GET') {
      const response = json({
        google_client_id: env.GOOGLE_CLIENT_ID || null,
        google_desktop_client_id: env.GOOGLE_DESKTOP_CLIENT_ID || null,
        providers: {
          email: emailLoginReady(env),
          google: Boolean(env.GOOGLE_CLIENT_ID),
          kakao: Boolean(env.KAKAO_CLIENT_ID && env.KAKAO_CLIENT_SECRET),
          naver: Boolean(oauthConfig('naver',env)),
          apple: Boolean(oauthConfig('apple',env))
        },
        mobile_google_login: Boolean(env.GOOGLE_CLIENT_ID),
        mobile_session_api: 1,
        mobile_oauth_login: true,
        toss_available: Boolean(proPrice(env) && env.TOSS_CLIENT_KEY && env.TOSS_SECRET_KEY)
      });
      const out = new Response(response.body, response);
      for (const [key, value] of Object.entries(headers)) out.headers.set(key, value);
      return out;
    }
    if (path === '/health' && request.method === 'GET') return json({service:'DOMINION Cloud',status:'online',login_configured:Boolean(env.GOOGLE_CLIENT_ID),models_configured:Boolean(freeModels(env).length)});
    if (!env.DB || !env.ALLOWED_ORIGIN) return err('Service not configured', 503);
    try {
      let response;
      // App sessions may never enter owner, billing or identity endpoints.
      const appAllowed=['/v1/auth/mobile/google','/v1/me','/v1/models','/v1/billing','/v1/chat/completions','/v1/auth/mobile/status','/v1/auth/mobile/renew','/v1/auth/mobile/logout','/v1/voice/capabilities','/v1/voice/transcriptions','/v1/voice/speech','/v1/voice/presets','/v1/voice/preview','/v1/push/config','/v1/push/register'];
      if(isAppRequest(request)&&!appAllowed.includes(path)&&!path.startsWith('/v1/agent/jobs')&&!path.startsWith('/v1/messenger/')&&!path.startsWith('/v1/realtime/')&&!path.startsWith('/v1/work')&&!path.startsWith('/v1/browser/')&&!path.startsWith('/v1/phone/')&&!path.startsWith('/v1/ui/screens/')&&!path.startsWith('/v1/voice/dictation/')&&path!=='/v1/connections'&&!path.startsWith('/v1/connections/'))return json({error:'Owner login required'},403,headers);
      if(path.startsWith('/v1/voice/dictation/stream/'))response=await dictationStream(request,env,path,ctx);
      else if(path.startsWith('/v1/voice/dictation/'))response=await dictationRoute(request,env,await account(request,env),path);
      else if(path==='/v1/connections'||path.startsWith('/v1/connections/'))response=await serviceConnectionRoute(request,env,await account(request,env),path,verifyGoogle);
      else if(path.startsWith('/v1/ui/screens/'))response=await nativeUiRoute(request,await account(request,env));
      else if(path.startsWith('/v1/agent/jobs')){const user=await account(request,env);response=await jobRoute(request,env,user,ctx,(messages,u)=>inferCloudJob(env,messages,u));}
       else if(path.startsWith('/v1/messenger/')){const user=await account(request,env);response=await messengerRoute(request,env,user);}
       else if(path==='/v1/realtime/chat/completions'&&request.method==='POST')response=await voiceCompletion(request,env,routeCompletion);
       else if(path.startsWith('/v1/realtime/')){const user=await account(request,env);response=await realtimeRoute(request,env,user);}
       else if(path.startsWith('/v1/work')){const user=await account(request,env);response=await workRoute(request,env,user,ctx,(u,m)=>inferCloudJob(env,m,u));}
       else if(path.startsWith('/v1/browser/')){const user=await account(request,env);response=await browserSessionRoute(request,env,user);}
       else if(path.startsWith('/v1/phone/')){const user=await account(request,env);response=await phoneProxyRoute(request,env,user);}
       else if(path==='/v1/push/config'&&request.method==='GET'){const user=await account(request,env);const config=pushConfig(env);response=user&&config?json(config):(config?err('Unauthorized',401):err('Push not configured',503));}
       else if(path==='/v1/push/register'&&request.method==='POST'){const user=await account(request,env);response=user?await registerAppPush(request,env,user):err('Unauthorized',401);}
       else if(path.startsWith('/v1/voice/')){const user=await account(request,env);response=await voiceRoute(request,env,user,path);}
      else if(path==='/v1/auth/mobile/google'&&request.method==='POST')response=await mobileGoogleLogin(request,env);
      else if(path==='/mobile/sign-in'&&request.method==='GET')response=await mobileSignInPage(request,env);
      else if(path==='/v1/auth/mobile/start'&&request.method==='POST')response=await startMobileSession(request,env);
      else if(path==='/v1/auth/mobile/status'&&request.method==='GET')response=await appStatus(request,env);
      else if(path==='/v1/auth/mobile/renew'&&request.method==='POST')response=await renewMobileApp(request,env);
      else if(path==='/v1/auth/mobile/logout'&&request.method==='POST')response=await disconnectApp(request,env);
      else if(path==='/v1/auth/mobile/browser/complete'&&request.method==='POST'){
        if(!sameOriginGoogleApprove)return err('Same-origin approval required',403);
        const body=await maxBody(request,12000);
        const pending=await pendingApp(env,body.id);
        if(pending?.app_name!=='DOMINION Mobile'||pending.capability!=='inference')return err('Mobile login unavailable',404);
        if(!pending||typeof body.credential!=='string'||body.credential.length>10000)return err('Mobile login unavailable',404);
        const identity=await verifyGoogle(body.credential,env);
        if(identity.nonce!==body.id||identity.aud!==env.GOOGLE_CLIENT_ID)return err('Google token not bound to this login',403);
        const id='google:'+identity.sub;
        await env.DB.prepare("INSERT INTO accounts(id,email,credits,created_at) VALUES(?,?,0,?) ON CONFLICT(id) DO UPDATE SET email=excluded.email").bind(id,String(identity.email||'').slice(0,320),now()).run();
        response=await approveApp(env,body.id,id);
      }
      else if (path === '/v1/auth/email/start' && request.method === 'POST') response = await startEmailLogin(request, env);
      else if (path === '/v1/auth/email/status' && request.method === 'POST') response = await pollEmailLogin(request, env);
      else if (path === '/v1/auth/email/verify' && ['GET','POST'].includes(request.method)) response = await verifyEmailLogin(request, env);
      else if (path === '/v1/auth/google' && request.method === 'POST') response = await login(request, env);
else if (path === '/v1/auth/google/code' && request.method === 'POST') response = await googleCodeLogin(request, env);
      else if (['/v1/auth/kakao/start','/v1/auth/naver/start','/v1/auth/apple/start'].includes(path) && request.method === 'GET')
        response = await oauthStart(request,env,path.split('/')[3]);
      else if (['/v1/auth/kakao/callback','/v1/auth/naver/callback','/v1/auth/apple/callback'].includes(path) && request.method === 'GET')
        response = await oauthCallback(request,env,path.split('/')[3]);
      else if (path === '/v1/models' && request.method === 'GET') {
        const user = await account(request, env);
        response = user ? json({ data: [{ id: 'dominion/free-auto', name: 'DOMINION Auto', object: 'model', free: true }, ...(await availableModels(env)).map(x => ({ id: x.id, name: x.name || x.id, object: 'model', free: true })), ...(user.scope==='app'?[]:paidModels(env)).map(x => ({ id: x.id, name: x.name, object: 'model', free: false, provider: x.provider, input_micro_krw: x.input_micro_krw, output_micro_krw: x.output_micro_krw }))] }) : err('Unauthorized', 401);
      }
      else if (path === '/v1/billing' && request.method === 'GET') {
        const user = await account(request, env);
        response = user ? await billingSummary(env, user) : err('Unauthorized',401);
      } else if (path === '/v1/billing/payments' && request.method === 'GET') {
        const user = await account(request, env);
        response = user ? await paymentHistory(env, user) : err('Unauthorized',401);
      } else if (path === '/v1/identity' && request.method === 'GET') {
        const user=await account(request,env);
        response=user ? json(await identityStatus(env,user)) : err('Unauthorized',401);
      } else if (path === '/v1/identity/start' && request.method === 'POST') {
        const user=await account(request,env);
        response=user ? await identityStart(env,user) : err('Unauthorized',401);
      } else if (path === '/v1/identity/confirm' && request.method === 'POST') {
        const user=await account(request,env);
        response=user ? await identityConfirm(request,env,user) : err('Unauthorized',401);
      } else if (path === '/v1/billing/checkout' && request.method === 'POST') {
        const user = await account(request, env);
        response = user ? await checkout(request,env,user) : err('Unauthorized',401);
      } else if (path === '/v1/billing/confirm' && request.method === 'POST') {
        const user = await account(request, env);
        response = user ? await confirmCheckout(request,env,user) : err('Unauthorized',401);
      } else if (path === '/v1/billing/orders' && request.method === 'GET') {
        const user = await account(request, env);
        if (!user) response = err('Unauthorized', 401);
        else {
          const orders = await env.DB.prepare('SELECT id,plan,amount_krw,status,created_at,paid_at FROM checkout_orders WHERE account_id=? ORDER BY created_at DESC LIMIT 30').bind(user.id).all();
          response = json({ orders: orders.results || [], settlement: 'managed_by_payment_provider' });
        }
      } else if (path === '/v1/me' && request.method === 'GET') {
        const user = await account(request, env);
        response = user ? json(user.scope==='app'?{account_id:user.id,credits_micro_krw:user.credits,scope:'free_inference',app_session_id:user.app_session_id,capability:user.capability}:{account_id: user.id, credits_micro_krw: user.credits}) : err('Unauthorized', 401);
      } else if (path === '/v1/chat/completions' && request.method === 'POST') {
        const user = await account(request, env);
        response = user ? await routeCompletion(request, env, user) : err('Unauthorized', 401);
      } else response = err('Not found', 404);
      if(response.status===101)return response;
      const out = new Response(response.body, response);
      for (const [k, v] of Object.entries(headers)) out.headers.set(k, v);
      return out;
    } catch (e) {
      return json({ error: 'Request rejected', detail: String(e.message || e) }, 400, headers);
    }
  }
};
