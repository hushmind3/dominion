// Node port of branch2 2a3ce003 hybrid_retrieval.rs. Local retrieval only.
import {createHash} from 'node:crypto'
const cache=new Map(),maxCache=2048
export function terms(text){
 const words=String(text).normalize('NFKC').toLowerCase().match(/[\p{L}\p{N}]+/gu)||[],out=new Set()
 for(const w of words){const chars=Array.from(w);if(chars.length<2)continue;out.add('w:'+w);if(/[가-힣]/.test(w))for(let i=0;i<chars.length-1;i++)out.add('g:'+chars.slice(i,i+2).join(''))}
 const chars=Array.from(words.join(''));for(let i=0;i<chars.length-2;i++)out.add('c:'+chars.slice(i,i+3).join(''))
 return out
}
const overlap=(a,b)=>{let n=0;for(const v of a)if(b.has(v))n++;return n}
export const lexical=(a,b)=>a.size&&b.size?overlap(a,b)/Math.sqrt(a.size*b.size):0
export function decodeVectors(payload,n){
 const rows=payload?.embeddings
 if(!Array.isArray(rows)||rows.length!==n||!rows.length)return null
 const d=rows[0]?.length
 if(!Number.isInteger(d)||d<1||d>4096)return null
 const out=[]
 for(const row of rows){if(!Array.isArray(row)||row.length!==d||row.some(x=>typeof x!=='number'||!Number.isFinite(x)))return null;const norm=Math.hypot(...row);if(!norm||!Number.isFinite(norm))return null;out.push(Float32Array.from(row,x=>x/norm))}
 return out
}
const cosine=(a,b)=>a.length===b.length?a.reduce((s,x,i)=>s+x*b[i],0):-1
const key=(model,text)=>model+':'+createHash('sha256').update(text).digest('hex')
const bounded=text=>{const a=Array.from(text);return a.length>4096?a.slice(0,3072).join('')+' … '+a.slice(-1024).join(''):text}
async function post(url,body,fetcher,signal){
 try{
  const timeout=AbortSignal.timeout(3000),r=await fetcher(url,{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(body),redirect:'error',signal:signal?AbortSignal.any([timeout,signal]):timeout})
  if(!r.ok||!r.body)return null
  let size=0;const chunks=[];for await(const chunk of r.body){size+=chunk.length;if(size>16*1024*1024)return null;chunks.push(chunk)}
  return JSON.parse(Buffer.concat(chunks).toString('utf8'))
 }catch{return null}
}
async function embed(input,model,fetcher,signal){
 const rows=input.map(t=>cache.get(key(model,t))),missing=[]
 for(let i=0;i<rows.length;i++)if(!rows[i])missing.push(i)
 const staged=[]
 for(let start=0;start<missing.length;start+=32){
  const ids=missing.slice(start,start+32)
  const result=await post('http://127.0.0.1:11434/api/embed',{model,input:ids.map(i=>bounded(input[i]))},fetcher,signal)
  const decoded=decodeVectors(result,ids.length);if(!decoded)return null
  for(let i=0;i<ids.length;i++){rows[ids[i]]=decoded[i];staged.push([key(model,input[ids[i]]),decoded[i]])}
 }
 if(rows.some(x=>!x||x.length!==rows[0].length))return null
 for(const [k,v] of staged){cache.set(k,v);while(cache.size>maxCache)cache.delete(cache.keys().next().value)}
 return rows
}
export function rerankSlots(payload,candidates,scores){
 const rows=payload?.results;if(!Array.isArray(rows)||rows.length!==candidates.length||!rows.length)return null
 const seen=new Set(),rank=[]
 for(const r of rows){const i=r?.index,s=r?.relevance_score??r?.score;if(!Number.isInteger(i)||i<0||i>=candidates.length||seen.has(i)||typeof s!=='number'||!Number.isFinite(s))return null;seen.add(i);rank.push([candidates[i],s])}
 rank.sort((a,b)=>b[1]-a[1]||a[0]-b[0]);const slots=candidates.map(i=>scores[i]).sort((a,b)=>b-a),out=[...scores]
 rank.forEach(([i],j)=>{out[i]=slots[j]+(slots[j]===slots[j-1]||slots[j]===slots[j+1]?(slots.length-j)*1e-12:0)})
 return out
}
function localReranker(base){
 try{const u=new URL(base);if(!['http:','https:'].includes(u.protocol)||!['127.0.0.1','[::1]','localhost'].includes(u.hostname)||u.username||u.password||u.search||u.hash)return null;return u.href.replace(/\/$/,'')+'/reranking'}catch{return null}
}
export async function hybridScores(query,documents,{model=process.env.DOMINION_EMBEDDING_MODEL,rerankUrl=process.env.DOMINION_RERANK_URL,fetcher=fetch,signal}={}){
 const q=terms(query),scores=documents.map(d=>lexical(q,terms(d))),short=(String(query).match(/[\p{L}\p{N}]{2,}/gu)||[]).length<2&&Array.from(query).length<12
 if(short||!model||!documents.length||documents.length>128)return {scores,method:short?'lexical-short-query':'lexical-fallback'}
 const input=model.startsWith('embeddinggemma-2')?['task: search result | query: '+query,...documents.map(d=>'title: none | text: '+d)]:[query,...documents]
 const vectors=await embed(input,model,fetcher,signal);if(!vectors)return {scores,method:'lexical-fallback'}
 const fused=scores.map((s,i)=>.7*Math.max(0,Math.min(1,(cosine(vectors[0],vectors[i+1])+1)/2))+.3*s)
 const order=fused.map((_,i)=>i).sort((a,b)=>fused[b]-fused[a]||a-b),endpoint=localReranker(rerankUrl)
 if(endpoint&&order.length>1&&fused[order[0]]-fused[order[1]]<.12){const ids=order.slice(0,32),payload=await post(endpoint,{query,documents:ids.map(i=>documents[i]),top_n:ids.length},fetcher,signal),ranked=rerankSlots(payload,ids,fused);if(ranked)return {scores:ranked,method:'local-embedding+local-cross-encoder-adaptive'}}
 return {scores:fused,method:'local-embedding+dense-lexical-calibrated'}
}
export function rankMemory(rows,query,relevance,method,at=Date.now(),algorithm={implementation:'recency-uses',parameters:{}}){
 const q=terms(query),normalized=String(query).normalize('NFKC').toLowerCase().replace(/[^\p{L}\p{N}]/gu,''),seen=new Set()
 return rows.map((r,i)=>{
  const importance=Math.max(0,Math.min(1,Number(r.importance??.5))),age=Math.max(0,(at-Date.parse(r.lastUsedAt||r.learnedAt||r.createdAt))/86400000),days=algorithm.parameters?.recencyDays??7,recent=Number.isFinite(age)&&age<=days?.5*(1-age/Math.max(days,1)):0
  const always=importance>=.7&&['preference','procedure'].includes(r.type)&&['owner_confirmed','owner_corrected'].includes(r.verification),matched=overlap(q,terms(r.text)),phrase=normalized.length>=2&&r.text.normalize('NFKC').toLowerCase().replace(/[^\p{L}\p{N}]/gu,'').includes(normalized)
  const uses=Math.min(8,Math.max(0,Number(r.uses)||0)),evidence=Math.min(8,new Set(r.sourceMessageIds||[]).size),bonus=algorithm.implementation==='fixed'?0:algorithm.implementation==='evidence-weighted'?uses*(algorithm.parameters?.usesWeight??.1)+evidence*(algorithm.parameters?.evidenceWeight??.2):uses*(algorithm.parameters?.usesWeight??.15)+recent
  const semantic=method.startsWith('local-embedding'),rel=relevance[i],score=(always?1:rel*10+(phrase?4:0))+importance+bonus
  return {...r,score,always,matched,phrase,retrievalEvidence:{relevance:rel,relevanceMethod:method,ownerConfirmed:['owner_confirmed','owner_corrected'].includes(r.verification)} ,eligible:always||matched>0||phrase||semantic&&rel>=.45}
 }).filter(r=>r.eligible).sort((a,b)=>Number(b.always)-Number(a.always)||b.score-a.score||String(b.createdAt||'').localeCompare(String(a.createdAt||''))||a.id.localeCompare(b.id)).filter(r=>{const k=JSON.stringify([r.sourceAuthorKey||'owner',r.text.normalize('NFKC').toLowerCase().replace(/\s+/g,' ').trim()]);if(seen.has(k))return false;seen.add(k);return true})
}
