// Product learning from verified Pi receipts, not a new model/tool loop.
// Original basis: principle.rs, distill.rs, improve.rs and experiments.rs.
import {createHash,randomInt} from 'node:crypto'
import {resolve,relative,isAbsolute} from 'node:path'
const hash=(...x)=>createHash('sha256').update(JSON.stringify(x)).digest('hex')
const fail=m=>{throw Object.assign(Error(m),{status:400})}
export const PRINCIPLE='변경에 실패하면 같은 변경을 무작정 반복하지 말고 대상의 현재 상태를 읽은 뒤 관찰에 맞춰 수정하고 실제 결과를 확인한다.'
export const revision=p=>hash(p.kind,p.principle,p.workspaceDir,p.criterionTypes)
export function pathDigest(cwd,path){
 if(typeof path!=='string'||!path||!cwd)return undefined
 const root=resolve(cwd),target=resolve(root,path),rel=relative(root,target)
 if(!rel||isAbsolute(rel)||rel==='..'||rel.startsWith('..'+(process.platform==='win32'?'\\':'/')))return undefined
 return hash(target)
}
// Conservative evidence: failed file mutation, successful read of that
// exact lexical path, then a successful mutation and independent file check.
// Temporal sequence is an observation, NOT a proven causal mechanism.
export function recoveryCases(job,criteria,verification,result){
 if(verification.taskOutcome!=='succeeded'||result.evidence?.complete!==true||!job.input.agentId)return []
 const receipts=result.evidence.receipts||[],out=[]
 for(const c of criteria.filter(c=>['file_changed','file_contains','file_equals'].includes(c.type))){
  const path=pathDigest(job.input.workspaceDir,c.path)
  if(!path)continue
  const matches=receipts.filter(r=>r.pathDigest===path&&!r.overlap)
  const mutation=r=>['write','edit'].includes(r.tool)
  const failed=matches.find(r=>mutation(r)&&r.failed===true)
  if(!failed)continue
  const read=matches.find(r=>r.tool==='read'&&r.success&&r.sequence>failed.sequence)
  const recovered=read&&matches.find(r=>mutation(r)&&r.success&&r.sequence>read.sequence)
  if(!recovered)continue
  // Distinct receipt identities must correspond to one actual completed run.
  if(new Set([failed.id,read.id,recovered.id]).size!==3)continue
  out.push({id:'case-'+hash(job.id,path).slice(0,40),jobId:job.id,sessionId:result.sessionId,agentId:job.input.agentId,providerId:result.providerId||job.input.providerId||job.profile?.providerId,model:result.model||job.input.model||job.profile?.model,criterionType:c.type,receiptIds:[failed.id,read.id,recovered.id],pathDigest:path,createdAt:new Date().toISOString()})
 }
 return [...new Map(out.map(c=>[c.id,c])).values()]
}
export function validateCases(raw){
 if(!Array.isArray(raw)||raw.length<10||raw.length>16)fail('독립 사례 10~16개 필요')
 const seen=new Set()
 return raw.map((x,i)=>{
  if(!x||typeof x.prompt!=='string'||!x.prompt.trim()||x.prompt.length>4000||typeof x.expected!=='string'||!x.expected.trim()||x.expected.length>4000)fail('사례 '+(i+1)+': prompt/expected 필요')
  const prompt=x.prompt.trim(),expected=x.expected.trim(),key=hash(prompt.normalize('NFKC').replace(/\s+/g,' ').toLowerCase())
  if(seen.has(key))fail('중복 사례');seen.add(key)
  return {id:key.slice(0,32),prompt,expected,order:randomInt(2)===0?['control','treatment']:['treatment','control']}
 })
}
export const exactPass=(text,expected)=>typeof text==='string'&&text.trim()===expected
// Exact paired sign test, two-sided, on discordant pairs. No fabricated CIs
// or claim that distinct prompts establish population-level independence.
export function pairedResult(pairs){
 const n=pairs.length,control=pairs.filter(p=>p.control===true).length,treatment=pairs.filter(p=>p.treatment===true).length
 const wins=pairs.filter(p=>p.control===false&&p.treatment===true).length,losses=pairs.filter(p=>p.control===true&&p.treatment===false).length,m=wins+losses
 let sum=0,choose=1;for(let k=0;k<=Math.min(wins,losses);k++){if(k>0)choose=choose*(m-k+1)/k;sum+=choose}
 const pValue=m?Math.min(1,2*sum/2**m):1
 return {independentUnits:n,controlSuccess:control,treatmentSuccess:treatment,delta:n?(treatment-control)/n:0,wins,losses,pValue,verdict:n>=10&&pValue<=0.05?wins>losses?'preliminary_support':'regressed':'inconclusive',oracleVersion:'exact-text-v1',scope:'owner-supplied-text-cases'}
}
