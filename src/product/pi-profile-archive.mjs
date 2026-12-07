// Bounded, integrity-checked, read-only snapshot of the native Pi profile.
// This file never writes to live Pi sessions, models, credentials or extensions.
import {lstat,readdir,readFile,realpath,mkdir,writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {join,relative,isAbsolute,sep,dirname} from 'node:path';

const ROOT_FILES=new Set(['settings.json','models.json','agents/settings.json']);
const TREE_DIRS=new Set(['sessions','agents','extensions','skills','prompts','themes']);
const MAX_FILE=64*1024*1024,MAX_TOTAL=192*1024*1024,MAX_FILES=20000;
const digest=buffer=>createHash('sha256').update(buffer).digest('hex');
const problem=(message)=>Object.assign(Error(message),{status:409});
const validPath=value=>typeof value==='string'&&value.length<=1024&&
 !value.includes('\\')&&!value.includes('\0')&&!value.startsWith('/')&&!/^[a-zA-Z]:/.test(value)&&
 !value.split('/').some(part=>!part||part==='.'||part==='..')&&
 (ROOT_FILES.has(value)||TREE_DIRS.has(value.split('/')[0]));
const inside=(root,target)=>{
 const relativePath=relative(root,target);
 return relativePath&&!relativePath.startsWith('..'+sep)&&relativePath!=='..'&&!isAbsolute(relativePath);
};

export async function capturePiProfile(agentDir,{includeAuth=false}={}){
 const root=await realpath(agentDir),entries=[],seen=new Set();
 let total=0;
 async function file(path){
  if(!validPath(path))throw problem('허용되지 않은 Pi 프로필 경로');
  if(path==='auth.json'&&!includeAuth)return;
  if(seen.has(path.toLowerCase()))throw problem('충돌하는 Pi 파일 경로');
  const location=join(root,...path.split('/'));
  const before=await lstat(location).catch(e=>e.code==='ENOENT'?null:Promise.reject(e));
  if(!before)return;
  if(!before.isFile()||before.isSymbolicLink()||before.size>MAX_FILE)throw problem('Pi 파일 형식 또는 크기 오류: '+path);
  const canonical=await realpath(location);
  if(!inside(root,canonical))throw problem('Pi 프로필 경로 이탈: '+path);
  const bytes=await readFile(canonical);
  const after=await lstat(location);
  if(!after.isFile()||after.isSymbolicLink()||after.size!==before.size||after.mtimeMs!==before.mtimeMs||bytes.length!==before.size)throw problem('백업 중 Pi 파일이 변경되었습니다: '+path);
  if(entries.length>=MAX_FILES||total+bytes.length>MAX_TOTAL)throw problem('Pi 프로필 백업 한도 초과');
  entries.push({path,sha256:digest(bytes),size:bytes.length,data:bytes.toString('base64')});
  total+=bytes.length;seen.add(path.toLowerCase());
 }
 async function walk(rel,depth=0){
  if(depth>12)throw problem('Pi 프로필 하위 디렉터리 깊이 제한');
  const location=join(root,...rel.split('/'));
  const meta=await lstat(location).catch(e=>e.code==='ENOENT'?null:Promise.reject(e));
  if(!meta)return;
  if(!meta.isDirectory()||meta.isSymbolicLink())throw problem('Pi 프로필 디렉터리 오류: '+rel);
  for(const name of (await readdir(location)).sort()){
   if(name==='node_modules'||name==='.git'||name==='dist'||name==='build')continue;
   const path=rel+'/'+name,child=await lstat(join(location,name));
   if(child.isSymbolicLink())throw problem('Pi 프로필 심볼릭 링크를 보존할 수 없습니다: '+path);
   if(child.isDirectory())await walk(path,depth+1);
   else if(child.isFile())await file(path);
   else throw problem('Pi 프로필 특수 파일을 보존할 수 없습니다: '+path);
  }
 }
 for(const name of ['settings.json','models.json','agents/settings.json'])await file(name);
 for(const name of [...TREE_DIRS].sort())await walk(name);
 if(includeAuth)throw problem('Pi 계정 자격증명은 현재 백업 정책에서 별도 관리합니다');
 return {format:'dominion-pi-profile-v1',files:entries,bytes:total,fileCount:entries.length,authIncluded:false};
}

export async function stagePiProfile(destination,snapshot){
 if(!snapshot||snapshot.format!=='dominion-pi-profile-v1'||!Array.isArray(snapshot.files)||snapshot.files.length>MAX_FILES)throw problem('Pi 프로필 복원 형식 오류');
 const seen=new Set();let total=0;
 // Validate every file before touching the staging directory.
 const files=snapshot.files.map(entry=>{
  if(!entry||!validPath(entry.path)||entry.path==='auth.json'||typeof entry.data!=='string'||typeof entry.sha256!=='string'||!/^[a-f0-9]{64}$/.test(entry.sha256)||!Number.isSafeInteger(entry.size)||entry.size<0||entry.size>MAX_FILE||seen.has(entry.path.toLowerCase()))throw problem('Pi 프로필 복원 경로·메타데이터 오류');
  seen.add(entry.path.toLowerCase());
  const decoded=Buffer.from(entry.data,'base64');
  if(decoded.length!==entry.size||decoded.toString('base64')!==entry.data||digest(decoded)!==entry.sha256)throw problem('Pi 프로필 원본 무결성 오류');
  total+=decoded.length;if(total>MAX_TOTAL)throw problem('Pi 프로필 복원 용량 초과');
  return {path:entry.path,data:decoded};
 });
 if(total!==snapshot.bytes||files.length!==snapshot.fileCount)throw problem('Pi 프로필 매니페스트가 일치하지 않습니다');
 const root=await realpath(destination);
 for(const {path,data} of files){
  const target=join(root,...path.split('/'));
  if(!inside(root,target))throw problem('Pi 복원 경로 이탈');
  await mkdir(dirname(target),{recursive:true,mode:0o700});
  await writeFile(target,data,{flag:'wx',mode:0o600});
 }
 return {count:files.length,bytes:total,authIncluded:false};
}
