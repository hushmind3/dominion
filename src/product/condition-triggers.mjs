// Persistent condition observation only. Never executes a command or model.
import {lstatSync,openSync,readSync,closeSync,fstatSync,constants,realpathSync} from 'node:fs';
import {resolve,dirname,relative,isAbsolute,sep} from 'node:path';
import {createHash} from 'node:crypto';
const fail=(msg)=>{throw Object.assign(Error(msg),{status:409})};
const valid=(p)=>typeof p==='string'&&p.length>=1&&p.length<=240&&!p.includes('\\')&&!p.includes('\0')&&!isAbsolute(p)&&p.split('/').every(x=>x&&x!=='.'&&x!=='..'&&!/^[.]/.test(x)&&!/[<>:"|?*\x00-\x1f]/.test(x)&&!/[ .]$/.test(x));
export function fileFingerprint(cwd,path){
 if(!valid(path))fail('감시 파일은 작업 폴더의 일반 상대 경로여야 합니다');
 const root=realpathSync(cwd),file=resolve(root,...path.split('/')),rel=relative(root,file);
 if(!rel||rel==='..'||rel.startsWith('..'+sep)||isAbsolute(rel))fail('감시 파일 경로 이탈');
 let cursor=dirname(file),missingParent=false;
 while(cursor!==root){
  const s=(()=>{try{return lstatSync(cursor)}catch(e){if(e.code==='ENOENT')return null;throw e}})();
  if(s&&(!s.isDirectory()||s.isSymbolicLink()))fail('감시 파일 부모 경로 변경 또는 링크');
  if(!s)missingParent=true;
  cursor=dirname(cursor);
 }
 if(missingParent)return 'absent';
 const st=(()=>{try{return lstatSync(file)}catch(e){if(e.code==='ENOENT')return null;throw e}})();
 if(!st)return 'absent';
 if(!st.isFile()||st.isSymbolicLink()||st.nlink!==1||st.size>1024*1024)fail('감시 파일은 1MiB 이하 일반 파일이어야 합니다');
 const fd=openSync(file,constants.O_RDONLY|(constants.O_NOFOLLOW||0)|(constants.O_NONBLOCK||0));
 try{
  const before=fstatSync(fd);
  if(!before.isFile()||before.ino!==st.ino||before.dev!==st.dev||before.size>1024*1024)fail('감시 파일이 읽는 중 변경되었습니다');
  const data=Buffer.alloc(before.size);let offset=0;
  while(offset<data.length){const n=readSync(fd,data,offset,data.length-offset,null);if(!n)break;offset+=n}
  const after=fstatSync(fd);
  if(offset!==data.length||before.mtimeMs!==after.mtimeMs||before.ctimeMs!==after.ctimeMs||before.size!==after.size)fail('감시 파일의 일관성이 깨졌습니다');
  return createHash('sha256').update(data).digest('hex');
 }finally{closeSync(fd)}
}
export function conditionSpec(cwd,value,confirm){
 if(value==null)return undefined;
 if(confirm!==true||!value||typeof value!=='object'||Array.isArray(value)||value.type!=='file_changed'||Object.keys(value).some(k=>!['type','path'].includes(k)))throw Object.assign(Error('조건부 실행을 명시적으로 승인하고 파일 경로를 지정하세요'),{status:400});
 return {type:'file_changed',path:value.path,baseline:fileFingerprint(cwd,value.path)};
}
