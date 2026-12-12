import {hash,randomToken} from './token_crypto.js';
const now=()=>Math.floor(Date.now()/1000);
const DAY=86400;
const MOBILE_IDLE=30*DAY, MOBILE_MAX=180*DAY;
const MOBILE_RENEW_THRESHOLD=7*DAY;
const valid=v=>typeof v==='string'&&/^[A-Za-z0-9_-]{43}$/.test(v);
const reply=(body,status=200)=>new Response(JSON.stringify(body),{status,headers:{'content-type':'application/json; charset=utf-8','cache-control':'no-store'}});
const fail=(error,status=400)=>reply({error},status);
const bearer=r=>/^Bearer (dapp_[A-Za-z0-9_-]{43})$/.exec(r.headers.get('authorization')||'')?.[1];
export const isAppRequest=r=>Boolean(bearer(r));
async function read(r){
 const text=await r.text();
 if(text.length>2048)return null;
 try{return JSON.parse(text)}catch{return null}
}
export async function appAccount(request,env){
 const token=bearer(request);if(!token)return null;
 return env.DB.prepare("SELECT a.id,a.credits,'app' AS scope,s.id AS app_session_id,s.capability FROM app_sessions s JOIN accounts a ON a.id=s.account_id WHERE s.token_hash=? AND s.app_name='DOMINION Mobile' AND s.capability='inference' AND s.status='approved' AND s.expires_at>?").bind(await hash(token),now()).first();
}
export async function startMobileSession(request,env){
 const body=await read(request);
 if(!body||Object.keys(body).length!==1||!valid(body.token_hash))return fail('Invalid mobile login request');
 const name='DOMINION Mobile',capability='inference';
 const issued=now(),id=randomToken();
 const ip=await hash('dominion-mobile-login:'+String(request.headers.get('cf-connecting-ip')||'unknown'));
 // A single SQL statement enforces the bound even for simultaneous starts.
 const inserted=await env.DB.prepare("INSERT INTO app_sessions(id,token_hash,app_name,capability,ip_hash,status,created_at,expires_at) SELECT ?,?,?,?,?,'pending',?,? WHERE (SELECT COUNT(*) FROM app_sessions WHERE ip_hash=? AND app_name='DOMINION Mobile' AND capability='inference' AND created_at>?)<20 ON CONFLICT(token_hash) DO NOTHING RETURNING id").bind(id,body.token_hash,name,capability,ip,issued,issued+600,ip,issued-600).first();
 if(!inserted)return fail('Login request limit or duplicate token',429);
 return reply({id,expires_in:600,status:'pending',verification_uri:new URL('/mobile/sign-in?code='+id,request.url).href});
}
export async function appStatus(request,env){
 const token=bearer(request);if(!token)return fail('Unauthorized',401);
 const row=await env.DB.prepare("SELECT id,status,expires_at FROM app_sessions WHERE token_hash=? AND app_name='DOMINION Mobile' AND capability='inference'").bind(await hash(token)).first();
 if(!row)return fail('Unknown mobile session',410);
 return reply({id:row.id,status:row.expires_at<=now()?'expired':row.status,expires_at:row.expires_at});
}
// Only active, account-bound mobile inference sessions can renew. Keep the
// same scoped token/id for existing phone/jobs/FCM consumers. Never revive
// expired or revoked credentials; impose an absolute reauthentication limit.
export async function renewMobileApp(request,env){
 const token=bearer(request);if(!token)return fail('Unauthorized',401);
 const issued=now(),digest=await hash(token);
 const row=await env.DB.prepare("UPDATE app_sessions SET expires_at=MIN(approved_at+?,?) WHERE token_hash=? AND app_name='DOMINION Mobile' AND capability='inference' AND status='approved' AND account_id IS NOT NULL AND approved_at IS NOT NULL AND expires_at>? AND expires_at<=? AND approved_at+?>? AND MIN(approved_at+?,?)>expires_at RETURNING id,status,expires_at").bind(MOBILE_MAX,issued+MOBILE_IDLE,digest,issued,issued+MOBILE_RENEW_THRESHOLD,MOBILE_MAX,issued,MOBILE_MAX,issued+MOBILE_IDLE).first();
 if(row)return reply(row);
 const current=await env.DB.prepare("SELECT id,status,expires_at FROM app_sessions WHERE token_hash=? AND app_name='DOMINION Mobile' AND capability='inference' AND status='approved' AND account_id IS NOT NULL AND expires_at>?").bind(digest,issued).first();
 return current?reply(current):fail('Mobile session expired or revoked',401);
}
export async function disconnectApp(request,env){
 const token=bearer(request);if(!token)return fail('Unauthorized',401);
 const row=await env.DB.prepare("UPDATE app_sessions SET status='revoked' WHERE token_hash=? AND app_name='DOMINION Mobile' AND capability='inference' RETURNING id").bind(await hash(token)).first();
 return row?reply({status:'revoked'}):fail('Unknown mobile session',410);
}
export async function pendingApp(env,id){
 if(!valid(id))return null;
 return env.DB.prepare("SELECT id,app_name,capability,expires_at FROM app_sessions WHERE id=? AND app_name='DOMINION Mobile' AND capability='inference' AND status='pending' AND expires_at>?").bind(id,now()).first();
}
export async function approveApp(env,id,userId){
 if(!valid(id))return fail('Invalid login challenge');
 const issued=now();
 const row=await env.DB.prepare("UPDATE app_sessions SET account_id=?,status='approved',approved_at=?,expires_at=? WHERE id=? AND app_name='DOMINION Mobile' AND capability='inference' AND status='pending' AND expires_at>? AND (SELECT COUNT(*) FROM app_sessions WHERE account_id=? AND app_name='DOMINION Mobile' AND capability='inference' AND status='approved' AND expires_at>?)<20 RETURNING id,app_name,capability,status,expires_at").bind(userId,issued,issued+MOBILE_IDLE,id,issued,userId,issued).first();
 return row?reply(row):fail('Mobile login unavailable or session limit reached',409);
}
