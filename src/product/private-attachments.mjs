// Product source storage, port of Rust attachments.rs at 2a3ce003.
import {DatabaseSync} from 'node:sqlite'
import {randomUUID,createHash} from 'node:crypto'
import {Worker} from 'node:worker_threads'
import {createRequire} from 'node:module'
import {join} from 'node:path'
import {pathToFileURL} from 'node:url'
import {ensureDocumentSchema,storeDocumentExtraction} from './memory.mjs'
const fail=(status,message)=>{throw Object.assign(Error(message),{status})}
const sha=b=>createHash('sha256').update(b).digest('hex')
const max=8*1024*1024,uuid=/^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/i
const imageMime=b=>b.subarray(0,8).equals(Buffer.from([137,80,78,71,13,10,26,10]))?'image/png':b.subarray(0,3).equals(Buffer.from([255,216,255]))?'image/jpeg':/^GIF8[79]a$/.test(b.subarray(0,6).toString())?'image/gif':b.subarray(0,4).toString()==='RIFF'&&b.subarray(8,12).toString()==='WEBP'?'image/webp':null
export function decodeSource(body){
 const name=typeof body.name==='string'?body.name.trim():''
 if(!name||Array.from(name).length>240||/[\/\\\p{Cc}\p{Cs}]/u.test(name))fail(400,'첨부 파일 이름 오류')
 if(typeof body.data!=='string'||body.data.length>Math.ceil(max/3)*4||body.data.length%4!==0||/[^A-Za-z0-9+/=]/.test(body.data))fail(400,'첨부 형식 또는 크기 오류')
 const data=Buffer.from(body.data,'base64')
 if(data.length>max||data.toString('base64')!==body.data)fail(400,'첨부 Base64 또는 크기 오류')
 const image=imageMime(data),pdf=data.subarray(0,5).toString()==='%PDF-'
 if(typeof body.mimeType==='string'&&body.mimeType.startsWith('image/')&&!image)fail(400,'이미지 원본 형식 오류')
 if((body.mimeType==='application/pdf'||/\.pdf$/i.test(name))&&!pdf)fail(400,'PDF 원본 형식 오류')
 let text=null
 if(!image&&!pdf)try{const s=new TextDecoder('utf-8',{fatal:true}).decode(data);if(!/[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]/.test(s))text=s}catch{}
 const mimeType=image||(pdf?'application/pdf':text!==null?'text/plain':'application/octet-stream')
 return {name,data,mimeType,isImage:!!image,sourceKind:image?'image':pdf?'pdf':text!==null?'text':'download',size:data.length,sha256:sha(data)}
}
export async function extractPdf(data){
 if(Number(process.versions.node.split('.')[0])<24)fail(503,'PDF 추출은 Node.js 24 이상이 필요합니다.')
 let url
 try{url=pathToFileURL(createRequire(join(process.cwd(),'package.json')).resolve('unpdf')).href}catch{fail(503,'PDF 추출 모듈이 없습니다. 저장소 루트에서 npm install을 실행하세요.')}
 return new Promise((resolve,reject)=>{
  const source="const {parentPort,workerData}=require('node:worker_threads'); (async()=>{const {getDocumentProxy}=await import(workerData.url);const pdf=await getDocumentProxy(new Uint8Array(workerData.data),{isEvalSupported:false,useWorkerFetch:false});if(pdf.numPages>200)throw Error('page limit');let text='';for(let n=1;n<=pdf.numPages;n++){const page=await pdf.getPage(n);const {items}=await page.getTextContent();text+=items.map(x=>typeof x.str==='string'?x.str+(x.hasEOL?'\\n':' '):'').join('')+'\\n';if(Array.from(text).length>200000)throw Error('text limit')}parentPort.postMessage({text,pages:pdf.numPages})})().catch(()=>parentPort.postMessage({error:true}))"
  const worker=new Worker(source,{eval:true,workerData:{url,data},resourceLimits:{maxOldGenerationSizeMb:192,maxYoungGenerationSizeMb:32}})
  let settled=false;const finish=(err,v)=>{if(settled)return;settled=true;clearTimeout(timer);void worker.terminate();err?reject(err):resolve(v)}
  const error=()=>Object.assign(Error('PDF 텍스트 추출 실패 또는 제한 초과'),{status:422})
  const timer=setTimeout(()=>finish(error()),20000)
  worker.once('message',v=>{if(v.error||typeof v.text!=='string'||!v.text.trim())finish(error());else finish(null,v)})
  worker.once('error',()=>finish(error()));worker.once('exit',()=>finish(error()))
 })
}
export function openPrivateAttachments(filename,pi,{extract=extractPdf}={}){
 const db=new DatabaseSync(filename)
 db.exec('PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000; CREATE TABLE IF NOT EXISTS product_private_attachment(id TEXT PRIMARY KEY,session_id TEXT NOT NULL,meta TEXT NOT NULL,data BLOB NOT NULL); CREATE INDEX IF NOT EXISTS product_private_attachment_session ON product_private_attachment(session_id); CREATE TABLE IF NOT EXISTS product_pdf_extraction(id TEXT PRIMARY KEY,source_sha256 TEXT NOT NULL,body TEXT NOT NULL); CREATE TABLE IF NOT EXISTS product_session_scope(session_id TEXT PRIMARY KEY,partition_key TEXT NOT NULL,agent_id TEXT);')
 ensureDocumentSchema(db)
 const row=id=>db.prepare('SELECT * FROM product_private_attachment WHERE id=?').get(id)
 const meta=r=>JSON.parse(r.meta)
 async function checkSession(id){
  if(typeof id!=='string'||!uuid.test(id))fail(400,'Pi 세션 ID 오류')
  const scope=db.prepare('SELECT partition_key FROM product_session_scope WHERE session_id=?').get(id)
  if(scope&&scope.partition_key!=='local')fail(403,'개인 대화 세션만 첨부할 수 있습니다.')
  const native=await pi.call('/api/sessions/'+encodeURIComponent(id)+'?tail=1&tree=summary')
  if(native.sessionId!==id||native.info?.id!==id||['subagent','side'].includes(native.info?.relation?.kind))fail(404,'개인 Pi 세션 없음')
 }
 function verified(r){
  const m=meta(r),data=Buffer.from(r.data)
  if(m.size!==data.length||data.length>max||m.sha256!==sha(data))fail(409,'첨부 원본 무결성 오류')
  return {...m,data,mime:m.mimeType}
 }
 async function upload(body){
  if(body.roomId!==undefined)fail(400,'개인 대화와 방 첨부는 구분됩니다.')
  await checkSession(body.sessionId)
  const {data,...m}=decodeSource(body),id=randomUUID(),record={...m,id,sessionId:body.sessionId,url:'/api/attachments/'+id+'/content'}
  db.prepare('INSERT INTO product_private_attachment VALUES(?,?,?,?)').run(id,body.sessionId,JSON.stringify(record),data)
  return record
 }
 async function read(id){
  const r=row(id);if(!r)return null
  await checkSession(r.session_id);return verified(r)
 }
 async function list(sessionId){
  await checkSession(sessionId)
  return db.prepare('SELECT meta FROM product_private_attachment WHERE session_id=? ORDER BY rowid').all(sessionId).map(meta)
 }
 async function prepare(body){
  await checkSession(body.sessionId)
  const ids=body.attachmentIds
  if(!Array.isArray(ids)||ids.length>8||new Set(ids).size!==ids.length||ids.some(id=>typeof id!=='string'||!uuid.test(id)))fail(400,'첨부 ID 오류')
  const files=ids.map(id=>{const r=row(id);if(!r||r.session_id!==body.sessionId)fail(400,'첨부 세션 불일치');return verified(r)})
  if(files.reduce((n,f)=>n+f.size,0)>24*1024*1024)fail(400,'첨부 합계 24MiB 제한')
  const images=[],texts=[]
  for(const f of files){
   if(f.isImage){images.push({type:'image',mimeType:f.mimeType,data:f.data.toString('base64')});continue}
   if(f.sourceKind==='download')fail(422,'이 파일은 다운로드 전용입니다. 모델이 읽을 수 있는 텍스트·이미지·PDF를 첨부하세요.')
   let text
   if(f.sourceKind==='pdf'){
    const cached=db.prepare('SELECT body FROM product_pdf_extraction WHERE id=? AND source_sha256=?').get(f.id,f.sha256)
    const result=cached?JSON.parse(cached.body):await extract(f.data)
    if(typeof result?.text!=='string'||!result.text.trim()||Array.from(result.text).length>200000)fail(422,'PDF 텍스트 추출 실패')
    await checkSession(body.sessionId)
    if(!row(f.id))fail(409,'PDF 원본이 삭제되었습니다.')
    storeDocumentExtraction(db,{...f,partitionKey:'local'},result);text=result.text
   }else text=new TextDecoder().decode(f.data)
   texts.push({name:f.name,text})
  }
  if(texts.reduce((n,f)=>n+Buffer.byteLength(f.text),0)>512*1024)fail(400,'모델 직접 전달 텍스트 합계 512KiB 제한')
  return {images,texts,marker:'[DOMINION_ATTACHMENTS:'+ids.join(',')+']'}
 }
 async function purge(sessionId){
  if(typeof sessionId!=='string'||!uuid.test(sessionId))fail(400,'Pi 세션 ID 오류')
  let missing=false
  try{await pi.call('/api/sessions/'+encodeURIComponent(sessionId)+'?tail=1&tree=summary')}catch(e){if(e.status!==404)throw e;missing=true}
  if(!missing)fail(409,'Pi 세션이 아직 존재합니다.')
  db.exec('BEGIN IMMEDIATE')
  try{db.prepare('DELETE FROM product_document_chunk WHERE partition_key=? AND session_id=?').run('local',sessionId);db.prepare('DELETE FROM product_pdf_extraction WHERE id IN (SELECT id FROM product_private_attachment WHERE session_id=?)').run(sessionId);const result=db.prepare('DELETE FROM product_private_attachment WHERE session_id=?').run(sessionId);db.exec('COMMIT');return {removed:Number(result.changes)}}catch(e){db.exec('ROLLBACK');throw e}
 }
 return {upload,read,list,prepare,purge,close:()=>db.close()}
}
