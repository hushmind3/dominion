// Product planning guidance, port of Rust policy.rs / plan_quality.rs.
import {createHash} from 'node:crypto'
const fail=(status,message)=>{throw Object.assign(Error(message),{status})}
const sha=v=>createHash('sha256').update(JSON.stringify(v)).digest('hex')
const words=s=>new Set(String(s).toLowerCase().match(/[\p{L}\p{N}_.-]{2,}/gu)||[])
const grams=s=>{const a=Array.from(String(s).toLowerCase().replace(/[^\p{L}\p{N}]/gu,''));return new Set(a.slice(1).map((x,i)=>a[i]+x))}
const hit=(a,b)=>[...a].filter(x=>b.has(x)).length
const verify=s=>/검증|확인|verify|check|test|assert/i.test(s)
const round=x=>Math.round(Math.max(0,Math.min(1,x))*10000)/10000
export function planQuality(plan,request){
 const p=String(plan).trim(),chars=Array.from(p).length
 if(!chars)return {main:0,independent:0}
 const steps=p.split('\n').filter(l=>/^\s*(?:[-*•] |\d+[.)] )/.test(l)).length
 let structure=steps===0?0:steps===1?.5:steps<=6?1:steps<=8?.7:.4
 if(verify(p))structure=Math.min(1,structure+.2)
 if(chars<20)structure*=.5;else if(chars>2000)structure*=.8
 const q=words(request),v=words(p),paths=[...q].filter(t=>t.includes('.')&&/\p{L}/u.test(t))
 const relevance=Math.min(1,(q.size?hit(q,v)/q.size:0)+(paths.length?.5*paths.filter(t=>v.has(t)).length/paths.length:0))
 const n=p.split('\n').filter(l=>Array.from(l.trim()).length>=2).length
 let other=n===0?0:n===1?.4:n<=8?.9:.6
 if(verify(p))other=Math.min(1,other+.15)
 if(/그리고|다음|then|after|먼저/i.test(p))other=Math.min(1,other+.1)
 if(chars<20)other*=.5
 const g=grams(request),pg=grams(p)
 return {main:round(.55*structure+.45*relevance),independent:round(.5*other+.5*(g.size?hit(g,pg)/g.size:0))}
}
export function createPlanningPolicy(body){
 if(body.slot!=='planning')fail(400,'순정 Pi 실행기를 변경하지 않는 planning 제품 정책만 지원합니다.')
 const name=typeof body.name==='string'?body.name.trim():'',rationale=typeof body.rationale==='string'?body.rationale:'',p=body.parameters
 if(!name||name.length>128||rationale.length>4096||!p||typeof p!=='object'||Array.isArray(p)||Object.keys(p).some(k=>!['outline','minChars'].includes(k))||typeof p.outline!=='boolean'||p.minChars!==undefined&&(!Number.isSafeInteger(p.minChars)||p.minChars<0||p.minChars>64000))fail(400,'정책 이름 또는 실행 가능한 파라미터 오류')
 const parameters={outline:p.outline,...(p.minChars!==undefined?{minChars:p.minChars}:{})},id='policy-'+sha(['planning',name,parameters])
 return {id,slot:'planning',name,parameters,rationale,revision:sha([id,parameters]),status:'candidate',evidenceGrade:'E0',createdAt:new Date().toISOString()}
}
export function planningGuidance(policy,prompt){
 if(!policy)return ''
 return policy.parameters.outline&&Array.from(prompt).length>=(policy.parameters.minChars||0)?'행동 전에 요청의 완료 조건과 순서, 검증 방법을 간단히 계획하고 실행하세요.':'별도 계획 설명을 요구하지 않습니다. 요청의 실행과 검증에 집중하세요.'
}
export function policyEvidence(pairs,result){
 const n=pairs.length,delta=key=>n?pairs.reduce((sum,p)=>sum+p.treatmentQuality[key]-p.controlQuality[key],0)/n:0
 const semanticDelta=delta('main'),independentSemanticDelta=delta('independent')
 return {...result,semanticDelta,independentSemanticDelta,semanticMetric:'plan_quality_v1+plan_quality_independent_v1',semanticVerified:semanticDelta>=.05&&independentSemanticDelta>=.05,qualityBasis:'final-response structure/relevance heuristic, not hidden plan trace'}
}
