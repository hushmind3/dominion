import {memoryExtensionStatus,installMemoryExtension} from './install-memory.mjs'
import {openProductMemory} from './memory.mjs'
import {join} from 'node:path'
const response=(res,status,data)=>{res.writeHead(status,{'content-type':'application/json; charset=utf-8','cache-control':'no-store','x-content-type-options':'nosniff'});res.end(JSON.stringify(data))}
async function readBody(req){
 if(!String(req.headers['content-type']).startsWith('application/json'))throw Object.assign(Error('JSON body required'),{status:415})
 const chunks=[];let size=0;for await(const chunk of req){size+=chunk.length;if(size>65536)throw Object.assign(Error('Body too large'),{status:413});chunks.push(chunk)}
 try{const v=JSON.parse(Buffer.concat(chunks).toString());if(!v||Array.isArray(v)||typeof v!=='object')throw Error();return v}catch{throw Object.assign(Error('Invalid JSON'),{status:400})}
}
export function productMiddleware(agentDir){
 if(!agentDir)throw Error('PI_CODING_AGENT_DIR required')
 const dbPath=join(agentDir,'dominion-product.sqlite')
 return (req,res,next)=>{
  const url=new URL(req.url,'http://localhost'),path=url.pathname
  if(!path.startsWith('/product-api/'))return next()
  const host=req.headers.host||'',origin=req.headers.origin
  if(!/^(127\.0\.0\.1|localhost):4322$/.test(host)||origin&&origin!=='http://'+host||req.headers['sec-fetch-site']==='cross-site')return response(res,403,{error:'Untrusted local request'})
  void (async()=>{
   let db
   try{
    const method=req.method
    if(path==='/product-api/memory/extension'&&method==='GET')return response(res,200,await memoryExtensionStatus(agentDir))
    if(path==='/product-api/memory/extension'&&method==='POST'){const body=await readBody(req);if(body.confirm!==true)return response(res,400,{error:'사용자 확인 필요'});return response(res,200,await installMemoryExtension(agentDir))}
    db=openProductMemory(dbPath);
    if(path==='/product-api/memories'&&method==='GET')return response(res,200,db.list())
    if(path==='/product-api/memories'&&method==='POST')return response(res,201,db.add(await readBody(req)))
    let m=path.match(/^\/product-api\/memory\/revise\/([^/]+)$/);if(m&&method==='POST')return response(res,200,db.revise(decodeURIComponent(m[1]),await readBody(req)))
    m=path.match(/^\/product-api\/memory\/transitions\/([^/]+)$/);if(m&&method==='GET')return response(res,200,db.transitions(decodeURIComponent(m[1])))
    m=path.match(/^\/product-api\/memories\/([^/]+)$/);if(m&&method==='DELETE')return response(res,200,db.remove(decodeURIComponent(m[1])))
    return response(res,404,{error:'Product endpoint not found'})
   }catch(e){return response(res,e.status||500,{error:e.status?e.message:'제품 데이터 처리 실패'})}finally{db?.close()}
  })()
 }
}
