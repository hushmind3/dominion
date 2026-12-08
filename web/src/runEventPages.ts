/** The run journal's global sequence can rewind on backup restore.
 * Reconcile strictly by seq; old rows must never mix with restored evidence. */
export function mergeRunEventRows<T extends {seq:number}>(
 current:readonly T[],incoming:readonly T[],reset=false
):T[]{
 const merged=reset?[]:[...current]
 const seen=new Set(merged.map(row=>row.seq))
 for(const row of incoming)if(!seen.has(row.seq)){merged.push(row);seen.add(row.seq)}
 return merged
}

export function runPageWasRestored(requestedAfter:number,returnedNextAfter:number):boolean{
 return requestedAfter>0&&returnedNextAfter<requestedAfter
}
