export type DraftUpdate=string|((previous:string)=>string)
export function updateDraft(drafts:Map<string,string>,key:string,update:DraftUpdate):string{
 const previous=drafts.get(key)??''
 const next=typeof update==='function'?update(previous):update
 if(next)drafts.set(key,next)
 else drafts.delete(key)
 return next
}
/** Only an actively selected new conversation transfers its follow-up.
 * A late session creation must not consume another conversation's draft. */
export function migrateDraft(drafts:Map<string,string>,sessionId:string,submitted:string,transferFollowUp:boolean){
 const before=drafts.get('')??''
 if(transferFollowUp){
  const remainder=before.trim()===submitted?'':before
  updateDraft(drafts,sessionId,previous=>previous||remainder)
  drafts.delete('')
 }else if(before.trim()===submitted){
  drafts.delete('')
 }
}
