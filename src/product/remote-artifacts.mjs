// Single-file bounded artifact port of tools_remote_artifacts.rs.
// No remote command execution here. Only owner-reviewed UTF-8 bytes.
import {createHash,randomUUID} from 'node:crypto'
import {realpathSync,lstatSync,openSync,fstatSync,readSync,closeSync,constants,writeFileSync,fsyncSync,renameSync,linkSync,unlinkSync} from 'node:fs'
import {join,dirname,basename} from 'node:path'
const limit=65536
const fail=m=>{throw Object.assign(Error(m),{status:409})}
export const sha256=v=>createHash('sha256').update(v).digest('hex')
export function validateArtifactPaths(paths,readOnly){
 if(paths===undefined)paths=[]
 if(!Array.isArray(paths)||paths.length>(readOnly?0:1)||!readOnly&&paths.length!==1)fail('Writer 작업당 산출물 파일 한 개를 지정하세요.')
 for(const p of paths){
  if(typeof p!=='string'||!p.length||p.length>260||p.split('/').some(x=>!x||x==='.'||x==='..'||/^[.]|[\\:<>"|?*\x00-\x1f\x7f]/.test(x)||/[ .]$/.test(x)||/^(?:secrets|credentials|node_modules|con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i.test(x)))fail('허용되지 않는 산출물 경로')
 }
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
export function artifactBaseline(cwd,paths){return paths.map(p=>{const {path,expectedSha256}=snapshotArtifact(cwd,p);return {path,expectedSha256}})}
export function validateArtifacts(bases,raw){
 if(!Array.isArray(raw)||raw.length!==bases.length)fail('산출물 개수 불일치')
 return bases.map((base,i)=>{
  const a=raw[i]
  if(!a||a.path!==base.path||typeof a.content!=='string'||a.content.includes('\0')||Buffer.byteLength(a.content)>limit||Buffer.from(a.content).toString('utf8')!==a.content||a.sha256!==sha256(a.content))fail('산출물 경로·내용·해시 불일치')
  return {path:a.path,content:a.content,sha256:a.sha256}
 })
}
export function collectArtifacts(cwd,bases){return bases.map(b=>{const s=snapshotArtifact(cwd,b.path);if(s.content===null)fail('원격 산출물 없음');return {path:b.path,content:s.content,sha256:s.expectedSha256}})}
export function artifactReview(cwd,task){
 const bases=task.artifactBases,artifacts=validateArtifacts(bases,task.artifacts)
 if(artifacts.length!==1)fail('산출물 없음')
 const a=artifacts[0],base=bases[0],current=snapshotArtifact(cwd,a.path)
 if(current.expectedSha256!==base.expectedSha256)fail('메인 PC 파일이 작업 제출 후 변경되었습니다. 병합 중단')
 // Full before/after with visible JSON escaping; digest binds exact bytes,
 // task identity, baseline, and target workspace, including final newlines.
 const reviewDigest=sha256(JSON.stringify([task.id,realpathSync(cwd),base,a]))
 return {remoteTaskId:task.id,teamId:task.teamId,status:'pending',reviewDigest,files:[{path:a.path,sha256:a.sha256}],patch:'--- '+a.path+' (기존)\n'+JSON.stringify(current.content,null,2)+'\n+++ '+a.path+' (변경)\n'+JSON.stringify(a.content,null,2)}
}
export function artifactCriteriaPass(criteria,base,a){
 return criteria.length>0&&criteria.every(c=>c.path===a.path&&(
  c.type==='file_exists'||c.type==='file_changed'&&base.expectedSha256!==a.sha256||
  c.type==='file_equals'&&a.content===c.content||c.type==='file_contains'&&a.content.includes(c.contains)))
}
export function applyArtifact(cwd,task,reviewDigest){
 if(artifactReview(cwd,task).reviewDigest!==reviewDigest)fail('검토 내용이 달라졌습니다.')
 const a=task.artifacts[0],before=snapshotArtifact(cwd,a.path)
 if(before.expectedSha256===a.sha256)return {changed:false,sha256:a.sha256}
 const temp=join(dirname(before.target),'.dominion-artifact-'+randomUUID()+'-'+basename(before.target).slice(0,32))
 let fd,created=false
 try{
  fd=openSync(temp,'wx',before.mode??0o600);created=true;writeFileSync(fd,a.content,'utf8');fsyncSync(fd);closeSync(fd);fd=undefined
  if(artifactReview(cwd,task).reviewDigest!==reviewDigest)fail('적용 직전 파일 변경')
  // Exclusive link for new file; atomic rename for an existing file.
  // Existing-file replacement requires exclusive owner access to workspace.
  if(before.content===null){linkSync(temp,before.target);unlinkSync(temp)}else renameSync(temp,before.target)
  created=false
  if(snapshotArtifact(cwd,a.path).expectedSha256!==a.sha256)fail('적용 후 해시 불일치')
  return {changed:true,sha256:a.sha256}
 }finally{if(fd!==undefined)closeSync(fd);if(created)try{unlinkSync(temp)}catch{}}
}
