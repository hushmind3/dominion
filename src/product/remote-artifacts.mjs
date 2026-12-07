// Bounded multi-file artifact port of tools_remote_artifacts.rs.
// No remote command execution here. Only owner-reviewed UTF-8 bytes.
import {createHash,randomUUID} from 'node:crypto'
import {realpathSync,lstatSync,openSync,fstatSync,readSync,closeSync,constants,writeFileSync,fsyncSync,renameSync,linkSync,unlinkSync} from 'node:fs'
import {join,dirname,basename} from 'node:path'
const limit=65536
const fail=m=>{throw Object.assign(Error(m),{status:409})}
export const sha256=v=>createHash('sha256').update(v).digest('hex')
export function validateArtifactPaths(paths,readOnly){
 if(paths===undefined)paths=[]
 if(!Array.isArray(paths)||paths.length>(readOnly?0:8)||!readOnly&&!paths.length)fail('Writer 작업당 산출물 파일 1~8개를 지정하세요.')
 for(const p of paths){
  if(typeof p!=='string'||!p.length||p.length>260||p.split('/').some(x=>!x||x==='.'||x==='..'||/^[.]|[\\:<>"|?*\x00-\x1f\x7f]/.test(x)||/[ .]$/.test(x)||/^(?:secrets|credentials|node_modules|con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i.test(x)))fail('허용되지 않는 산출물 경로')
 }
 const canonical=paths.map(p=>p.normalize('NFC').toLowerCase())
 if(canonical.some((p,i)=>canonical.some((q,j)=>i!==j&&(p===q||p.startsWith(q+'/')))))fail('중복 또는 겹치는 산출물 경로')
 return [...paths]
}
export function snapshotArtifact(cwd,path){
 validateArtifactPaths([path],false)
 const root=realpathSync(cwd),parts=path.split('/');let current=root
 for(const p of parts.slice(0,-1)){current=join(current,p);const s=lstatSync(current);if(!s.isDirectory()||s.isSymbolicLink())fail('산출물 상위 폴더는 기존 일반 디렉터리여야 합니다.')}
 const target=join(current,parts.at(-1))
 let st;try{st=lstatSync(target)}catch(e){if(e.code==='ENOENT')return {path,expectedSha256:null,target,content:null};throw e}
 if(!st.isFile()||st.isSymbolicLink()||st.size>limit||st.nlink!==1)fail('산출물은 64KiB 이하 일반 파일이어야 합니다.')
 const fd=openSync(target,constants.O_RDONLY|(constants.O_NOFOLLOW||0)|(constants.O_NONBLOCK||0))
 try{
  const before=fstatSync(fd);if(!before.isFile()||before.ino!==st.ino||before.dev!==st.dev||before.size>limit)fail('파일 변경 감지')
  const bytes=Buffer.alloc(before.size);let offset=0
  while(offset<bytes.length){const n=readSync(fd,bytes,offset,bytes.length-offset,null);if(!n)break;offset+=n}
  const after=fstatSync(fd)
  if(offset!==bytes.length||after.size!==before.size||after.mtimeMs!==before.mtimeMs||after.ctimeMs!==before.ctimeMs)fail('파일 읽는 중 변경')
  const content=new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(bytes)
  if(!Buffer.from(content).equals(bytes)||content.includes('\0'))fail('UTF-8 텍스트만 허용')
  return {path,expectedSha256:sha256(bytes),target,content,mode:st.mode&0o777}
 }finally{closeSync(fd)}
}
export function artifactBaseline(cwd,paths){validateArtifactPaths(paths,paths.length===0);let size=0;return paths.map(p=>{const s=snapshotArtifact(cwd,p);size+=Buffer.byteLength(s.content??'');if(size>limit)fail('기존 산출물 전체 64KiB 초과');return {path:s.path,expectedSha256:s.expectedSha256}})}
export function validateArtifacts(bases,raw){
 validateArtifactPaths(bases.map(b=>b.path),bases.length===0)
 if(!Array.isArray(raw)||raw.length!==bases.length)fail('산출물 개수 불일치')
 let total=0
 return bases.map((base,i)=>{
  const a=raw[i]
  if(!a||a.path!==base.path||typeof a.content!=='string'||a.content.includes('\0')||Buffer.byteLength(a.content)>limit||Buffer.from(a.content).toString('utf8')!==a.content||a.sha256!==sha256(a.content))fail('산출물 경로·내용·해시 불일치')
  total+=Buffer.byteLength(a.content);if(total>limit)fail('산출물 전체 64KiB 초과')
  return {path:a.path,content:a.content,sha256:a.sha256}
 })
}
export function collectArtifacts(cwd,bases){return validateArtifacts(bases,bases.map(b=>{const s=snapshotArtifact(cwd,b.path);if(s.content===null)fail('원격 산출물 없음');return {path:b.path,content:s.content,sha256:s.expectedSha256}}))}
export function artifactReview(cwd,task){
 const bases=task.artifactBases,artifacts=validateArtifacts(bases,task.artifacts)
 if(!artifacts.length)fail('산출물 없음')
 const current=artifacts.map((a,i)=>{
  const s=snapshotArtifact(cwd,a.path)
  if(s.expectedSha256!==bases[i].expectedSha256)fail('메인 PC 파일이 작업 제출 후 변경되었습니다: '+a.path)
  return s
 })
 if(current.reduce((n,s)=>n+Buffer.byteLength(s.content??''),0)>limit)fail('기존 산출물 전체 64KiB 초과')
 const reviewDigest=sha256(JSON.stringify([task.id,realpathSync(cwd),bases,artifacts]))
 return {remoteTaskId:task.id,teamId:task.teamId,status:'pending',reviewDigest,files:artifacts.map(a=>({path:a.path,sha256:a.sha256})),patch:artifacts.map((a,i)=>'--- '+a.path+' (기존)\n'+JSON.stringify(current[i].content,null,2)+'\n+++ '+a.path+' (변경)\n'+JSON.stringify(a.content,null,2)).join('\n\n')}
}
export function artifactCriteriaPass(criteria,bases,artifacts){
 const files=new Map(validateArtifacts(bases,artifacts).map((a,i)=>[a.path,{a,base:bases[i]}]))
 return files.size>0&&[...files.keys()].every(p=>criteria.some(c=>c.path===p))&&criteria.every(c=>{
  const f=files.get(c.path);if(!f)return false
  const {a,base}=f
  return c.type==='file_exists'||c.type==='file_changed'&&base.expectedSha256!==a.sha256||
   c.type==='file_equals'&&a.content===c.content||c.type==='file_contains'&&a.content.includes(c.contains)
 })
}
export function applyArtifact(cwd,task,reviewDigest){
 if(artifactReview(cwd,task).reviewDigest!==reviewDigest)fail('검토 내용이 달라졌습니다.')
 const staged=[],files=[]
 try{
  // Prepare every file before changing any target. No automatic rollback
  // after a partial filesystem failure: owner must inspect uncertain effects.
  for(const a of task.artifacts){
   const before=snapshotArtifact(cwd,a.path)
   if(before.expectedSha256===a.sha256){files.push({path:a.path,changed:false,sha256:a.sha256});continue}
   const temp=join(dirname(before.target),'.dominion-artifact-'+randomUUID()+'-'+basename(before.target).slice(0,32))
   const fd=openSync(temp,'wx',before.mode??0o600)
   const item={a,before,temp};staged.push(item)
   try{writeFileSync(fd,a.content,'utf8');fsyncSync(fd)}finally{closeSync(fd)}
  }
  if(artifactReview(cwd,task).reviewDigest!==reviewDigest)fail('적용 직전 파일 변경')
  for(const {a,before,temp} of staged){
   if(snapshotArtifact(cwd,a.path).expectedSha256!==before.expectedSha256)fail('파일 적용 직전 충돌: '+a.path)
   if(before.content===null){linkSync(temp,before.target);unlinkSync(temp)}else renameSync(temp,before.target)
   if(snapshotArtifact(cwd,a.path).expectedSha256!==a.sha256)fail('적용 후 해시 불일치: '+a.path)
   files.push({path:a.path,changed:true,sha256:a.sha256})
  }
  for(const a of task.artifacts)if(snapshotArtifact(cwd,a.path).expectedSha256!==a.sha256)fail('최종 산출물 해시 불일치: '+a.path)
  return {changed:files.some(f=>f.changed),files,...(files.length===1?{sha256:files[0].sha256}:{})}
 }catch(e){
  throw Object.assign(Error(String(e.message||e)+'; 전체 산출물의 실제 상태 확인 필요'),{status:e.status||409})
 }finally{for(const {temp} of staged)try{unlinkSync(temp)}catch{}}
}
