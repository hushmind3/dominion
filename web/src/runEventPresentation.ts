/** Limit event inspector work without modifying the canonical journal. */
const sensitiveKey=/^(?:authorization|proxy[-_]?authorization|cookie|set[-_]?cookie|password|passphrase|secret|credentials?|client[-_]?secret|private[-_]?key|api[-_]?key|access[-_]?token|refresh[-_]?token|x[-_]?api[-_]?key)$/i

export function safeRunEventValue(value:unknown,depth=0):unknown{
 if(depth>8)return '[nested details omitted]'
 if(typeof value==='string')return value.length>3000?value.slice(0,3000)+'… [truncated]':value
 if(Array.isArray(value)){
  const rows=value.slice(0,100).map(row=>safeRunEventValue(row,depth+1))
  if(value.length>100)rows.push('… '+(value.length-100)+' additional entries omitted')
  return rows
 }
 if(value&&typeof value==='object'){
  const entries=Object.entries(value).slice(0,80)
  const result:Record<string,unknown>={}
  for(const [key,item] of entries){
   result[key]=sensitiveKey.test(key)?'[redacted]':safeRunEventValue(item,depth+1)
  }
  if(Object.keys(value).length>80)result['…']='Additional fields omitted'
  return result
 }
 return value
}

export function formatRunEventDetail(event:unknown):string{
 const display=JSON.stringify(safeRunEventValue(event),null,2)||''
 return display.length>24_000?display.slice(0,24_000)+'\n… [truncated]':display
}
