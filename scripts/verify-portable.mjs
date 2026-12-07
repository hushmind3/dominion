// Verify the SHA-256 inventory shipped in the Pi-only portable archive.
// This is drift detection, not a trusted publisher signature.
import {lstat,realpath,readFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {join,resolve,relative,isAbsolute,sep} from 'node:path';
import {pathToFileURL} from 'node:url';
const root=resolve(new URL('../',import.meta.url).pathname);
const safe=p=>typeof p==='string'&&p.length>0&&p.length<=1024&&!p.includes('\\')&&!p.includes('\0')&&!isAbsolute(p)&&p.split('/').every(x=>x&&x!=='.'&&x!=='..');
export async function verifyPortable(folder,{ifPresent=false}={}){
 const location=await realpath(resolve(folder));
 const manifestPath=join(location,'SHA256-MANIFEST.json');
 let meta;
 try{meta=await lstat(manifestPath)}catch(error){if(error.code==='ENOENT'&&ifPresent)return {verified:false,reason:'no packaged manifest'};throw error}
 if(!meta.isFile()||meta.isSymbolicLink()||meta.size>8*1024*1024)throw Error('Invalid portable manifest');
 const manifest=JSON.parse(await readFile(manifestPath,'utf8'));
 if(manifest.format!=='dominion-pc-portable-v1'||!Array.isArray(manifest.files)||!manifest.files.length||manifest.files.length>50000)throw Error('Invalid portable manifest schema');
 const seen=new Set();let total=0;
 for(const record of manifest.files){
  if(!record||!safe(record.path)||seen.has(record.path.toLowerCase())||!Number.isSafeInteger(record.bytes)||record.bytes<0||record.bytes>128*1024*1024||!/^[a-f0-9]{64}$/.test(record.sha256))throw Error('Unsafe manifest path or entry');
  seen.add(record.path.toLowerCase());
  let current=location;
  for(const part of record.path.split('/')){
   current=join(current,part);
   const stat=await lstat(current);
   if(stat.isSymbolicLink())throw Error('Portable symlink rejected: '+record.path);
  }
  const rel=relative(location,current);
  if(!rel||rel==='..'||rel.startsWith('..'+sep)||isAbsolute(rel))throw Error('Portable path escape');
  const stat=await lstat(current);
  if(!stat.isFile()||stat.size!==record.bytes)throw Error('Portable file size differs: '+record.path);
  const bytes=await readFile(current);
  if(bytes.length!==record.bytes||createHash('sha256').update(bytes).digest('hex')!==record.sha256)throw Error('Portable SHA mismatch: '+record.path);
  total+=bytes.length;
 }
 return {verified:true,fileCount:seen.size,bytes:total,signatureVerified:false,note:'SHA-256 detects modifications; use authenticated GitHub releases for provenance'};
}
async function main(){
 const idx=process.argv.indexOf('--root');
 const target=idx>=0&&process.argv[idx+1]?process.argv[idx+1]:process.cwd();
 const result=await verifyPortable(target,{ifPresent:process.argv.includes('--if-present')});
 console.log(JSON.stringify(result));
 if(!result.verified&&!process.argv.includes('--if-present'))process.exitCode=1;
}
if(process.argv[1]&&pathToFileURL(resolve(process.argv[1])).href===import.meta.url)main().catch(error=>{console.error(error);process.exitCode=1});
