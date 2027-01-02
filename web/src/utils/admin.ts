// The pairing/device/peer admin listener is loopback-only on the default port
// and is never exposed through Tailscale Serve. The web UI asks the public
// health endpoint which admin port the running engine actually bound.
let adminOrigin='http://127.0.0.1:4318'
let adminOriginResolved=false

export async function resolveAdminOrigin(){
 if(adminOriginResolved)return
 try{
  const response=await fetch('/api/health',{cache:'no-store',signal:AbortSignal.timeout(4000)})
  const info=await response.json()
  if(Number.isInteger(info?.adminPort)&&info.adminPort>0&&info.adminPort<65536){
   adminOrigin=`http://127.0.0.1:${info.adminPort}`
  }
  adminOriginResolved=true
 }catch{/* keep the default and retry on the next request */}
}

export async function admin<T>(path:string,body?:unknown,timeoutMs=8000):Promise<T>{
 await resolveAdminOrigin()
 const response=await fetch(adminOrigin+path,{
  method:body===undefined?'GET':'POST',
  headers:body===undefined?undefined:{'Content-Type':'application/json'},
  body:body===undefined?undefined:JSON.stringify(body),
  cache:'no-store',
  signal:AbortSignal.timeout(timeoutMs)
 })
 const value=await response.json().catch(()=>({}))
 if(!response.ok)throw new Error(typeof value?.error==='string'?value.error:'admin_unavailable')
 return value as T
}
