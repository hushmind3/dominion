/** Coalesce identical in-flight status requests and retain one short-lived
 * response. A failed request must not poison later retries. */
export function cachedAsync<T>(fetchValue:()=>Promise<T>,ttlMs=30_000,clock=()=>Date.now()):()=>Promise<T>{
 let cached:T|undefined
 let hasValue=false
 let expiresAt=0
 let pending:Promise<T>|null=null
 return()=>{
  if(hasValue&&clock()<expiresAt)return Promise.resolve(cached as T)
  if(pending)return pending
  const next=Promise.resolve().then(fetchValue).then(value=>{
   cached=value
   hasValue=true
   expiresAt=clock()+ttlMs
   return value
  })
  pending=next.then(
   value=>{pending=null;return value},
   error=>{pending=null;throw error}
  )
  return pending
 }
}
