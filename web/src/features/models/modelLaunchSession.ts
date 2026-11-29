/** Persist only bounded, well-formed model launch intentions within one browser session.
 * A stale retry must not silently relaunch a model after the user returns days later. */
export type PendingLaunch={jobId:string;repo:string;optionId:string;revision:string;createdAt:number}
export type PendingEngineLaunch={id:string;from:'installed'|'search';createdAt:number}
export const launchKey='dominion-model-pending-launch'
export const engineLaunchKey='dominion-model-engine-retry'
const maxAgeMs=24*60*60*1000
const validTime=(at:unknown,now:number)=>typeof at==='number'&&Number.isSafeInteger(at)&&at<=now&&now-at<maxAgeMs
const validText=(value:unknown):value is string=>typeof value==='string'&&value.trim().length>0&&value.length<2048

export function parsePendingLaunch(raw:string|null,now=Date.now()):PendingLaunch|null {
 if(!raw)return null
 try{
  const item=JSON.parse(raw) as Partial<PendingLaunch>
  if(validText(item.jobId)&&validText(item.repo)&&validText(item.optionId)&&typeof item.revision==='string'&&validTime(item.createdAt,now))
   return {jobId:item.jobId,repo:item.repo,optionId:item.optionId,revision:item.revision,createdAt:item.createdAt as number}
 }catch{/* Malformed storage is discarded. */}
 return null
}
export function parsePendingEngineLaunch(raw:string|null,now=Date.now()):PendingEngineLaunch|null {
 if(!raw)return null
 try{
  const item=JSON.parse(raw) as Partial<PendingEngineLaunch>
  if(validText(item.id)&&(item.from==='installed'||item.from==='search')&&validTime(item.createdAt,now))
   return {id:item.id,from:item.from,createdAt:item.createdAt as number}
 }catch{/* Malformed storage is discarded. */}
 return null
}
export function readPendingLaunch(storage:Pick<Storage,'getItem'|'removeItem'>=window.sessionStorage):PendingLaunch|null {
 try{
  const result=parsePendingLaunch(storage.getItem(launchKey))
  if(!result)storage.removeItem(launchKey)
  return result
 }catch{return null}
}
export function readPendingEngineLaunch(storage:Pick<Storage,'getItem'|'removeItem'>=window.sessionStorage):PendingEngineLaunch|null {
 try{
  const result=parsePendingEngineLaunch(storage.getItem(engineLaunchKey))
  if(!result)storage.removeItem(engineLaunchKey)
  return result
 }catch{return null}
}
