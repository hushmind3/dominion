// Product SQLite snapshot, not a backup of native Pi sessions or auth files.
import {DatabaseSync,backup} from 'node:sqlite'
import {randomBytes,randomUUID,createCipheriv,createDecipheriv,createHash} from 'node:crypto'
import {mkdir,readFile,writeFile,readdir,lstat,open,rename,rm,mkdtemp,realpath} from 'node:fs/promises'
import {join,basename} from 'node:path'
import {capturePiProfile,stagePiProfile} from './pi-profile-archive.mjs'
const fail=(status,message)=>{throw Object.assign(Error(message),{status})}
const sha=b=>createHash('sha256').update(b).digest('hex')
const MAX=512*1024*1024,MAGIC=Buffer.from('DOMINION-PRODUCT-BACKUP-v1\n')
export function productBackups(agentDir,dbPath){
 const dir=join(agentDir,'product-backups'),keys=join(agentDir,'product-backup-keys')
 let maintenance=false,busy=false
 async function init(){
  for(const p of [dir,keys]){await mkdir(p,{recursive:true,mode:0o700});const s=await lstat(p);if(!s.isDirectory()||s.isSymbolicLink())fail(409,'백업 디렉터리 오류')}
 }
 async function readRegular(path,max){const s=await lstat(path);if(!s.isFile()||s.isSymbolicLink()||s.size>max)fail(409,'백업 파일 형식 또는 크기 오류');return readFile(path)}
 async function keyStatus(){
  await init()
  const versions=(await readdir(keys)).map(n=>/^key-(\d+)\.bin$/.exec(n)).filter(Boolean).map(m=>Number(m[1])).filter(Number.isSafeInteger).sort((a,b)=>a-b)
  if(!versions.length){try{await writeFile(join(keys,'key-1.bin'),randomBytes(32),{mode:0o600,flag:'wx'})}catch(e){if(e.code!=='EEXIST')throw e};return {activeVersion:1,versions:[1]}}
  return {activeVersion:versions.at(-1),versions}
 }
 async function key(v){const b=await readRegular(join(keys,'key-'+v+'.bin'),32);if(b.length!==32)fail(409,'백업 암호키 오류');return b}
 async function exclusive(fn){if(busy)fail(409,'다른 백업 작업 진행 중');busy=true;try{return await fn()}finally{busy=false}}
 async function create(options={}){
  if(!options||typeof options!=='object'||typeof options.includePi!=='boolean'&&options.includePi!==undefined)fail(400,'Pi 백업 옵션 오류')
  const includePi=options.includePi===true
  return exclusive(async()=>{
   await init();const {activeVersion}=await keyStatus(),stage=await mkdtemp(join(dir,'.stage-')),raw=join(stage,'snapshot.sqlite')
   try{
    const source=new DatabaseSync(dbPath,{readOnly:true});try{await backup(source,raw)}finally{source.close()}
    const sqlite=await readRegular(raw,MAX)
    const snap=new DatabaseSync(raw,{readOnly:true});let count=0
    try{if(snap.prepare('PRAGMA quick_check').get().quick_check!=='ok')fail(409,'백업 SQLite 무결성 오류');for(const table of ['product_room_attachments','product_private_attachment'])if(snap.prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name=?").get(table))count+=Number(snap.prepare('SELECT COUNT(*) AS n FROM '+table).get().n)}finally{snap.close()}
    let channelKeyDigest=null,channelKey=null;try{channelKey=await readRegular(join(agentDir,'dominion-channel.key'),32);if(channelKey.length!==32)fail(409,'채널 암호키 오류');channelKeyDigest=sha(channelKey)}catch(e){if(e.code!=='ENOENT')throw e}
    const pi=includePi?await capturePiProfile(agentDir):null
    const bundled=includePi?Buffer.from(JSON.stringify({format:'dominion-product-and-pi-v2',sqlite:sqlite.toString('base64'),pi,channelKey:channelKey?.toString('base64')||null})):sqlite
    if(bundled.length>MAX)fail(409,'암호화 백업 최대 용량 초과')
    const bytes=bundled
    const meta={version:includePi?2:1,keyVersion:activeVersion,sha256:sha(bytes),size:bytes.length,createdAt:new Date().toISOString(),scope:includePi?'product-and-pi':'product-sqlite',attachmentsIncluded:true,channelKeyDigest,piFiles:pi?.fileCount||0,piBytes:pi?.bytes||0,authIncluded:false}
    const header=Buffer.from(JSON.stringify(meta)+'\n'),iv=randomBytes(12),cipher=createCipheriv('aes-256-gcm',await key(activeVersion),iv);cipher.setAAD(Buffer.concat([MAGIC,header]))
    const data=Buffer.concat([MAGIC,header,iv,cipher.update(bytes),cipher.final(),cipher.getAuthTag()])
    const name='product-'+Date.now()+'-'+randomUUID()+'.enc',path=join(dir,name)
    await writeFile(path,data,{flag:'wx',mode:0o600})
    return {ok:true,name,path,bytes:data.length,encrypted:true,attachmentsIncluded:true,currentAttachmentCount:count,scope:meta.scope,nativeSessionsIncluded:includePi,piFileCount:pi?.fileCount||0,piBytes:pi?.bytes||0,authIncluded:false}
   }finally{await rm(stage,{recursive:true,force:true})}
  })
 }
 async function list(){
  await init();const result=[]
  for(const name of await readdir(dir)){if(!/^product-\d+-[a-f0-9-]+\.enc$/.test(name))continue
   const path=join(dir,name),s=await lstat(path);if(!s.isFile()||s.isSymbolicLink())continue
   let scope='product-sqlite',piFileCount=0
   try{
    const handle=await open(path,'r');let prefix
    try{const chunk=Buffer.alloc(8192);const {bytesRead}=await handle.read(chunk,0,chunk.length,0);prefix=chunk.subarray(0,bytesRead)}finally{await handle.close()}
    if(prefix.subarray(0,MAGIC.length).equals(MAGIC)){
     const end=prefix.indexOf(10,MAGIC.length)
     if(end>MAGIC.length&&end-MAGIC.length<4096){const meta=JSON.parse(prefix.subarray(MAGIC.length,end).toString());if(meta.version===2&&meta.scope==='product-and-pi'){scope=meta.scope;piFileCount=meta.piFiles||0}}
    }
   }catch{}
   result.push({name,path,bytes:s.size,encrypted:true,attachmentsIncluded:true,modifiedAt:s.mtime.toISOString(),scope,piFileCount})
  }
  return result.sort((a,b)=>b.modifiedAt.localeCompare(a.modifiedAt))
 }
 async function restore(body){
  if(!maintenance||body.confirm!==true)fail(409,'유지보수 모드 및 명시 확인 필요')
  return exclusive(async()=>{
   await init();const name=body.path
   if(typeof name!=='string'||!/^product-\d+-[a-f0-9-]+\.enc$/.test(name)||basename(name)!==name)fail(400,'백업 파일명 오류')
   const enc=await readRegular(join(dir,name),MAX+65536)
   if(!enc.subarray(0,MAGIC.length).equals(MAGIC))fail(400,'백업 버전 오류')
   const end=enc.indexOf(10,MAGIC.length);if(end<0||end-MAGIC.length>8192||enc.length<end+29)fail(400,'백업 헤더 오류')
   const header=enc.subarray(MAGIC.length,end+1),meta=JSON.parse(header.toString()),offset=end+1
   if(![1,2].includes(meta.version)||meta.scope!==(meta.version===2?'product-and-pi':'product-sqlite')||!Number.isSafeInteger(meta.keyVersion)||meta.keyVersion<1||!Number.isSafeInteger(meta.size)||meta.size>MAX)fail(400,'백업 메타데이터 오류')
   const cipher=createDecipheriv('aes-256-gcm',await key(meta.keyVersion),enc.subarray(offset,offset+12));cipher.setAAD(Buffer.concat([MAGIC,header]));cipher.setAuthTag(enc.subarray(-16))
   let raw;try{raw=Buffer.concat([cipher.update(enc.subarray(offset+12,-16)),cipher.final()])}catch{fail(409,'백업 인증 실패')}
   if(raw.length!==meta.size||sha(raw)!==meta.sha256)fail(409,'백업 원본 해시 오류')
   // Always stage separately: a live Pi session and WAL database must never
   // be overwritten while the product is running.
   let sqlite=raw,profile=null,channelKey=null
   if(meta.version===2){
    let bundled;try{bundled=JSON.parse(raw.toString('utf8'))}catch{fail(409,'Pi 통합 백업 데이터 형식 오류')}
    if(bundled.format!=='dominion-product-and-pi-v2'||typeof bundled.sqlite!=='string'||!bundled.pi)fail(409,'Pi 통합 백업 매니페스트 오류')
    sqlite=Buffer.from(bundled.sqlite,'base64')
    if(sqlite.toString('base64')!==bundled.sqlite||sqlite.length>MAX)fail(409,'제품 DB 인코딩 오류')
    profile=bundled.pi
    if(bundled.channelKey!=null){
     if(typeof bundled.channelKey!=='string')fail(409,'채널 암호키 인코딩 오류')
     channelKey=Buffer.from(bundled.channelKey,'base64')
     if(channelKey.length!==32||channelKey.toString('base64')!==bundled.channelKey||sha(channelKey)!==meta.channelKeyDigest)fail(409,'채널 암호키 무결성 오류')
    }
   }
   const target=await mkdtemp(join(dir,'restored-')),path=join(target,'dominion-product.sqlite')
   try{
    await writeFile(path,sqlite,{flag:'wx',mode:0o600})
    const db=new DatabaseSync(path,{readOnly:true})
    try{if(db.prepare('PRAGMA integrity_check').get().integrity_check!=='ok')fail(409,'복원 SQLite 무결성 오류')}finally{db.close()}
    const native=profile?await (async()=>{const staged=join(target,'pi-profile');await mkdir(staged,{mode:0o700});return stagePiProfile(staged,profile)})():null
    if(channelKey)await writeFile(join(target,'dominion-channel.key'),channelKey,{flag:'wx',mode:0o600})
    return {ok:true,restored:true,liveReplaced:false,path,scope:meta.scope,nativeSessionsIncluded:!!native,piFileCount:native?.count||0,stagedPiPath:native?join(target,'pi-profile'):undefined,channelKeyIncluded:!!channelKey,channelKeyDigest:meta.channelKeyDigest,authIncluded:false}
   }catch(e){await rm(target,{recursive:true,force:true});throw e}
  })
 }
 async function rotate(){
  if(!maintenance)fail(409,'유지보수 모드 필요')
  return exclusive(async()=>{const s=await keyStatus(),v=s.activeVersion+1;await writeFile(join(keys,'key-'+v+'.bin'),randomBytes(32),{flag:'wx',mode:0o600});return {activeVersion:v,retainedVersions:[...s.versions,v],reencrypted:0}})
 }
 return {create,list,restore,keyStatus,rotate,status:()=>({maintenance,busy,scope:'backup-restore-copy',piProfileSupported:true}),setMaintenance:enabled=>{if(busy||typeof enabled!=='boolean')fail(409,'백업 작업 중이거나 설정 오류');maintenance=enabled;return {maintenance}},secretStatus:()=>({unsupported:true,previousKeys:0})}
}
