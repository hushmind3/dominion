/** A common ordering contract for durable histories: recent jobs first,
 * without mutating the endpoint snapshot or relying on SQLite row ordering. */
export type TimedRecord={id:string;queuedAt?:string;createdAt?:string;startedAt?:string}
export function newestFirst<T extends TimedRecord>(items:readonly T[]):T[]{
 const time=(record:TimedRecord)=>{
  const value=record.queuedAt||record.createdAt||record.startedAt||''
  const millis=Date.parse(value)
  return Number.isFinite(millis)?millis:0
 }
 return [...items].sort((a,b)=>time(b)-time(a)||a.id.localeCompare(b.id))
}
