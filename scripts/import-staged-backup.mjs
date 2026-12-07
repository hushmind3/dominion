// Explicit offline migration into a BRAND NEW Pi profile. This never
// replaces a running SQLite database, active Pi session, or user auth.
import {DatabaseSync} from 'node:sqlite';
import {capturePiProfile,stagePiProfile} from '../src/product/pi-profile-archive.mjs';
import {lstat,realpath,mkdir,rm,copyFile,readFile} from 'node:fs/promises';
import {constants} from 'node:fs';
import {resolve,join,basename,dirname,relative,isAbsolute,sep} from 'node:path';
import {pathToFileURL} from 'node:url';

const fail=(message)=>{throw Object.assign(Error(message),{status:409})};
export async function importStagedBackup(source,destination,{confirm=false}={}){
 if(confirm!==true)fail('Explicit offline migration confirmation required');
 const from=await realpath(resolve(source));
 if(!/^restored-[\w-]+$/.test(basename(from))||basename(dirname(from))!=='product-backups')fail('Only a verified product-backups/restored-* folder can be imported');
 const target=resolve(destination),rel=relative(from,target),back=relative(target,from);
 if(!rel||!back||!isAbsolute(rel)&&!rel.startsWith('..'+sep)&&rel!=='..'||!isAbsolute(back)&&!back.startsWith('..'+sep)&&back!=='..')fail('Restore source and destination must be separate');
 const sourceStats=await lstat(from);if(!sourceStats.isDirectory()||sourceStats.isSymbolicLink())fail('Restore source directory invalid');
 const db=join(from,'dominion-product.sqlite'),info=await lstat(db);
 if(!info.isFile()||info.isSymbolicLink()||info.size>512*1024*1024)fail('Staged product database invalid');
 const handle=new DatabaseSync(db,{readOnly:true});
 try{if(handle.prepare('PRAGMA integrity_check').get().integrity_check!=='ok')fail('Staged SQLite integrity check failed')}finally{handle.close()}
 const profile=join(from,'pi-profile');
 const p=await lstat(profile).catch(e=>e.code==='ENOENT'?null:Promise.reject(e));
 if(!p||!p.isDirectory()||p.isSymbolicLink())fail('Native Pi profile is absent from this staged backup');
 const snapshot=await capturePiProfile(profile);
 if(!snapshot.fileCount)fail('Staged Pi profile is empty');
 const keyPath=join(from,'dominion-channel.key'),keyStat=await lstat(keyPath).catch(e=>e.code==='ENOENT'?null:Promise.reject(e));
 let key=null;
 if(keyStat){
  if(!keyStat.isFile()||keyStat.isSymbolicLink()||keyStat.size!==32)fail('Invalid staged channel key');
  key=await readFile(keyPath);if(key.length!==32)fail('Invalid channel key read');
 }
 // mkdir without recursive=true is the lease: an existing directory or
 // symlink is NEVER a destination and can never be overwritten.
 await mkdir(target,{mode:0o700});
 try{
  const files=await stagePiProfile(target,snapshot);
  await copyFile(db,join(target,'dominion-product.sqlite'),constants.COPYFILE_EXCL);
  if(key)await copyFile(keyPath,join(target,'dominion-channel.key'),constants.COPYFILE_EXCL);
  const restored=new DatabaseSync(join(target,'dominion-product.sqlite'),{readOnly:true});
  try{if(restored.prepare('PRAGMA integrity_check').get().integrity_check!=='ok')fail('Imported SQLite integrity mismatch')}finally{restored.close()}
  return {ok:true,target,piFiles:files.count,piBytes:files.bytes,productDbBytes:info.size,channelKeyIncluded:!!key,
   liveReplaced:false,authImported:false,nextStep:'Select new PI_CODING_AGENT_DIR after the current DOMINION process has been closed; reauthenticate providers separately.'};
 }catch(error){await rm(target,{recursive:true,force:true});throw error}
}
async function main(){
 const args=process.argv,at=x=>{const i=args.indexOf(x);return i>=0?args[i+1]:undefined};
 const result=await importStagedBackup(at('--source'),at('--destination'),{confirm:args.includes('--confirm')});
 console.log(JSON.stringify(result));
}
if(process.argv[1]&&pathToFileURL(resolve(process.argv[1])).href===import.meta.url)main().catch(e=>{console.error(e);process.exitCode=1});
