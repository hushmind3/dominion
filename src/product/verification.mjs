// Product acceptance predicates ported from branch2 verification.rs (2a3ce003).
// Independent filesystem observations and native Pi receipts; never run shell here.
import {realpathSync,lstatSync,openSync,fstatSync,readSync,closeSync,constants} from 'node:fs'
import {resolve,relative,isAbsolute,dirname} from 'node:path'
import {createHash} from 'node:crypto'
import {pathDigest} from './strategy-transfer.mjs'
const fields={file_exists:['path'],file_absent:['path'],file_changed:['path'],file_contains:['path','contains'],file_equals:['path','content'],tool_succeeded:['tool'],command_succeeded:['command']}
const fail=message=>{throw Object.assign(Error(message),{status:400})}
export function validateCriteria(raw=[],verifyCommand){
 if(!Array.isArray(raw)||raw.length>20)fail('검증 조건은 최대 20개 배열이어야 합니다.')
 const out=raw.map(c=>{
  if(!c||!Object.hasOwn(fields,c.type))fail('지원하지 않는 검증 조건')
  const clean={type:c.type}
  for(const k of fields[c.type]){if(typeof c[k]!=='string'||!c[k].trim()||c[k].length>4096||c[k].includes('\0'))fail(c.type+' 조건에 '+k+' 필요');clean[k]=c[k]}
  if(clean.path&&(isAbsolute(clean.path)||clean.path.startsWith('\\')||clean.path.split(/[\\/]/).includes('..')||/^[A-Za-z]:/.test(clean.path)))fail('검증 경로는 작업 폴더 내부의 상대 경로여야 합니다.')
  return clean
 })
 if(verifyCommand!==undefined){if(typeof verifyCommand!=='string'||verifyCommand.length>2048)fail('검증 명령은 최대 2048자');if(verifyCommand.trim()&&!out.some(c=>c.type==='command_succeeded'&&c.command.trim()===verifyCommand.trim()))out.push({type:'command_succeeded',command:verifyCommand.trim()})}
 if(out.length>20)fail('검증 조건은 최대 20개')
 return out
}
const inside=(root,path)=>{const rel=relative(root,path);return rel!==''&&!isAbsolute(rel)&&rel!=='..'&&!rel.startsWith('..'+(process.platform==='win32'?'\\':'/'))}
function observe(cwd,name,read=false){
 const root=realpathSync(cwd),path=resolve(root,name)
 if(!inside(root,path))throw Error('작업 폴더 밖 경로')
 // Reject symlinks, including existing ancestors, and do not follow missing parents.
 let cursor=path,missing=false
 while(cursor!==root){try{const st=lstatSync(cursor);if(st.isSymbolicLink())throw Error('심볼릭 링크 검증 불가')}catch(e){if(e.code!=='ENOENT')throw e;missing=true}cursor=dirname(cursor)}
 if(missing)return {kind:'absent'}
 if(!inside(root,realpathSync(path)))throw Error('작업 폴더 밖 경로')
 const st=lstatSync(path)
 if(!st.isFile())return {kind:'other'}
 if(!read)return {kind:'file'}
 if(st.size>8*1024*1024)throw Error('검증 파일 8MiB 제한')
 const fd=openSync(path,constants.O_RDONLY|(constants.O_NOFOLLOW||0)|(constants.O_NONBLOCK||0))
 try{
  const before=fstatSync(fd)
  if(!before.isFile()||before.dev!==st.dev||before.ino!==st.ino||before.size>8*1024*1024)throw Error('파일 상태 변경')
  const data=Buffer.alloc(before.size);let n=0
  while(n<data.length){const got=readSync(fd,data,n,data.length-n,null);if(!got)break;n+=got}
  const after=fstatSync(fd)
  if(n!==data.length||after.size!==before.size||after.mtimeMs!==before.mtimeMs||after.ctimeMs!==before.ctimeMs)throw Error('검증 중 파일 변경')
  return {kind:'file',sha256:createHash('sha256').update(data).digest('hex'),data}
 }finally{closeSync(fd)}
}
export function prepareCriteria(cwd,criteria){
 return criteria.map(c=>{
  if(c.type!=='file_changed')return c
  const {data,...baseline}=observe(cwd,c.path,true)
  if(baseline.kind==='other')throw Error('변경 검증 대상은 일반 파일이어야 합니다.')
  return {...c,baseline}
 })
}
// Match actual native toolCall -> toolResult IDs in order. A result without
// an observed call, an unknown error bit, or an unmatched name is not evidence.
export function nativeReceipts(messages,cwd){
 const pending=new Map(),seen=new Set(),out=[];let invalid=false,sequence=0
 for(const m of messages){
  if(m.role==='assistant'&&Array.isArray(m.content)){const batch=m.content.filter(b=>b.type==='toolCall'),potentialWrites=batch.filter(b=>!['read','ls','grep','find'].includes(b.toolName??b.name)).length;for(const b of batch){if(b.type!=='toolCall')continue;const id=b.toolCallId??b.id,name=b.toolName??b.name,args=b.input??b.arguments;if(typeof id!=='string'||typeof name!=='string'||seen.has(id))continue;seen.add(id);pending.set(id,{id,name,arguments:args,sequence:++sequence,overlap:potentialWrites>1||[...pending.values()].some(x=>!['read','ls','grep','find'].includes(x.name))})}}
  if(m.role==='bashExecution'||m.role==='custom')invalid=true
  if(m.role==='toolResult'&&!pending.has(m.toolCallId))invalid=true
  if(m.role==='toolResult'&&pending.has(m.toolCallId)){
   const b=pending.get(m.toolCallId);pending.delete(m.toolCallId)
   out.push({id:b.id,tool:b.name,sequence:b.sequence,overlap:b.overlap,command:b.name==='bash'&&typeof b.arguments?.command==='string'?b.arguments.command:undefined,pathDigest:pathDigest(cwd,b.arguments?.path),failed:m.toolName===b.name&&m.isError===true,success:m.toolName===b.name&&m.isError===false})
  }
 }
 return {receipts:out.sort((a,b)=>a.sequence-b.sequence),complete:pending.size===0&&!invalid}
}
export function evaluateCriteria(cwd,criteria,evidence){
 const receipts=evidence?.complete===true?evidence.receipts||[]:[]
 const checks=criteria.map(c=>{
  let passed=false,reason
  try{
   if(c.type==='tool_succeeded')passed=receipts.some(x=>x.tool===c.tool&&x.success)
   else if(c.type==='command_succeeded'){
    const index=receipts.findLastIndex(x=>x.tool==='bash'&&x.success&&!x.overlap&&x.command?.trim()===c.command.trim())
    // A later potential side effect invalidates the previous test.
    passed=index>=0&&receipts.slice(index+1).every(x=>['read','ls','grep','find'].includes(x.tool)&&x.success)
   }else{
    const current=observe(cwd,c.path,['file_changed','file_contains','file_equals'].includes(c.type))
    if(c.type==='file_exists')passed=current.kind==='file'
    if(c.type==='file_absent')passed=current.kind==='absent'
    if(c.type==='file_changed')passed=current.kind==='file'&&!!c.baseline&&(c.baseline.kind!=='file'||current.sha256!==c.baseline.sha256)
    if(c.type==='file_equals')passed=current.kind==='file'&&current.data.equals(Buffer.from(c.content))
    if(c.type==='file_contains')passed=current.kind==='file'&&current.data.includes(Buffer.from(c.contains))
   }
  }catch(e){reason=e.message}
  return {type:c.type,target:c.path||c.tool||c.command,passed,...(reason?{reason}:{})}
 })
 return {taskOutcome:!checks.length?'answered_unverified':checks.every(c=>c.passed)?'succeeded':'failed',checks}
}
