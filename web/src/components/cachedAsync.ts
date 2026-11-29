/** Coalesce identical status requests. Invalidating discards stale results
 * even when a previous fetch is still in flight (e.g. model installation). */
export type InvalidatableAsync<T>=(()=>Promise<T>)&{invalidate:()=>void}

export function cachedAsync<T>(
 fetchValue:()=>Promise<T>,ttlMs=30_000,clock=()=>Date.now()
):InvalidatableAsync<T>{
 let cached:T|undefined
 let hasValue=false
 let expiresAt=0
 let pending:Promise<T>|null=null
 let generation=0
 const load=(()=>{
  if(hasValue&&clock()<expiresAt)return Promise.resolve(cached as T)
  if(pending)return pending
  const ticket=generation
  const next=Promise.resolve().then(fetchValue).then(value=>{
   if(ticket===generation){
    cached=value
    hasValue=true
    expiresAt=clock()+ttlMs
   }
   return value
  })
  let joined:Promise<T>
  joined=next.finally(()=>{
   if(pending===joined)pending=null
  })
  pending=joined
  return joined
 }) as InvalidatableAsync<T>
 load.invalidate=()=>{
  generation++
  hasValue=false
  expiresAt=0
  pending=null
 }
 return load
}
