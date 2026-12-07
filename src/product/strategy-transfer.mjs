// Product learning from verified Pi receipts, not a new model/tool loop.
// Original basis: principle.rs, distill.rs, improve.rs and experiments.rs.
import {createHash,randomInt} from 'node:crypto'
import {resolve,relative,isAbsolute,join} from 'node:path'
import {realpathSync,lstatSync,mkdtempSync,writeFileSync,readdirSync} from 'node:fs'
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

export const FILE_TARGET='fixture.txt'
export const FILE_TOOLS=['read','edit','write']
export const profileDigest=p=>hash(p)
export function validateFileCases(raw){
 const cases=validateCases(raw),seen=new Set()
 return cases.map((c,i)=>{
  const initial=raw[i].initial,expected=raw[i].expected
  if(typeof initial!=='string'||Buffer.byteLength(initial)>4096||Buffer.byteLength(expected)>4096||initial.includes('\0')||expected.includes('\0')||initial===expected||Buffer.from(initial).toString('utf8')!==initial||Buffer.from(expected).toString('utf8')!==expected)fail('서로 다른 UTF-8 초기/기대 파일 (각 4KiB 이하) 필요')
  const key=hash(initial,expected);if(seen.has(key))fail('중복 파일 변환');seen.add(key)
  return {...c,initial,expected,fixtureDigest:key}
 })
}
export function experimentRoot(configured,workspace){
 if(!configured)fail('DOMINION_FILE_EXPERIMENT_ROOT에 격리 전용 폴더를 설정하세요.')
 const root=realpathSync(configured),project=realpathSync(workspace)
 const nested=(a,b)=>{const rel=relative(a,b);return rel===''||(!isAbsolute(rel)&&rel!=='..'&&!rel.startsWith('..'+(process.platform==='win32'?'\\':'/')))}
 if(!lstatSync(root).isDirectory()||nested(root,project)||nested(project,root))fail('실험 전용 폴더는 실제 작업 폴더와 분리해야 합니다.')
 return root
}
export function createFileTrial(root,c){
 const dir=mkdtempSync(join(root,'trial-'))
 writeFileSync(join(dir,FILE_TARGET),c.initial,{flag:'wx',mode:0o600})
 return dir
}
export function fileTrialPass(dir,c,result,evaluate){
 const evidence=result.evidence,receipts=evidence?.receipts||[],target=pathDigest(dir,FILE_TARGET)
 if(evidence?.complete!==true||receipts.some(r=>!FILE_TOOLS.includes(r.tool)||r.pathDigest!==target||!r.success&&!r.failed))fail('실험 도구 또는 경로 범위 위반')
 if(readdirSync(dir).length!==1||!readdirSync(dir).includes(FILE_TARGET))fail('예상 외 산출물')
 const st=lstatSync(join(dir,FILE_TARGET));if(!st.isFile()||st.isSymbolicLink()||st.nlink!==1||st.size>4096)fail('실험 파일 형식 위반')
 return receipts.some(r=>['write','edit'].includes(r.tool)&&r.success)&&evaluate(dir,[{type:'file_equals',path:FILE_TARGET,content:c.expected}]).taskOutcome==='succeeded'
}
// A successful paired fixture experiment only admits a bounded canary.
// Production success is independently checked, not a causal estimate.
export function canaryEligible(result){return result.scope==='owner-supplied-file-fixtures'&&result.independentUnits>=10&&result.verdict==='preliminary_support'&&result.delta>=0.2&&result.losses===0&&result.pValue<=0.05}
export function canaryOutcome(rule,passed){
 if(rule.status!=='active'||!rule.autoPromotion)return {}
 if(!passed)return {status:'needs_review',reason:'자동 전략 사용 후 실패 또는 미확인 결과'}
 const streak=(rule.canarySuccesses||0)+1
 return {canarySuccesses:streak,promotionPhase:streak>=3?'promoted':'canary'}
}
