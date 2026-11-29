/** Unified upload policy for private and group conversations.
 * Enforced before allocating preview object URLs or starting an HTTP upload. */
export type AttachmentMode='chat'|'room'
export type AttachmentFailure='type'|'file-size'|'count'|'total-size'
export type AttachmentLike={name:string;size:number;type:string;lastModified:number}
export const maxAttachmentFiles=8
export const maxAttachmentBytes=8*1024*1024
export const maxAttachmentBatchBytes=24*1024*1024
const roomImages=new Set(['image/png','image/jpeg','image/webp','image/gif'])
const chatExtensions=/\.(txt|md|csv|json|xml|ts|tsx|js|mjs|py|rs|yaml|yml|html|css|log|sql)$/i
export function supportsAttachment(file:AttachmentLike,mode:AttachmentMode){
 if(roomImages.has(file.type))return true
 if(mode==='room')return false
 return /^text\//.test(file.type)||/^application\/(json|xml)$/.test(file.type)||chatExtensions.test(file.name)
}
export function selectAttachments<T extends AttachmentLike>(existing:readonly T[],incoming:readonly T[],mode:AttachmentMode):{files:T[];error:AttachmentFailure|null}{
 if(incoming.some(file=>!supportsAttachment(file,mode)))return {files:[],error:'type'}
 if(incoming.some(file=>file.size>maxAttachmentBytes||file.size<0||!Number.isFinite(file.size)))return {files:[],error:'file-size'}
 const keys=new Set(existing.map(file=>file.name+'\u0000'+file.size+'\u0000'+file.lastModified))
 const files=incoming.filter(file=>{const key=file.name+'\u0000'+file.size+'\u0000'+file.lastModified;if(keys.has(key))return false;keys.add(key);return true})
 if(existing.length+files.length>maxAttachmentFiles)return {files:[],error:'count'}
 if([...existing,...files].reduce((total,file)=>total+file.size,0)>maxAttachmentBatchBytes)return {files:[],error:'total-size'}
 return {files,error:null}
}
