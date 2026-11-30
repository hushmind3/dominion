import {useLayoutEffect,useRef,useState,type Dispatch,type SetStateAction} from 'react'
import {migrateDraft,updateDraft} from '../features/conversations/drafts'

const conversationDrafts = new Map<string,string>()

/** Draft edits belong to the original conversation, including async errors
 * after navigation. Do not persist private unsent text in local storage. */
export function useChatDraft(scope:string|undefined):[
 string, Dispatch<SetStateAction<string>>, (sessionId:string,submitted:string)=>void,
 (sessionId:string|undefined,update:SetStateAction<string>)=>void
] {
 const key=scope??''
 const drafts=useRef(conversationDrafts)
 const activeScope=useRef(key)
 const [value,updateValue]=useState(()=>drafts.current.get(key)??'')

 useLayoutEffect(()=>{
  if(activeScope.current===key)return
  activeScope.current=key
  updateValue(drafts.current.get(key)??'')
 },[key])

 const setDraftFor=(sessionId:string|undefined,update:SetStateAction<string>)=>{
  const target=sessionId??''
  const next=updateDraft(drafts.current,target,update)
  if(activeScope.current===target)updateValue(next)
 }
 const setDraft:Dispatch<SetStateAction<string>>=update=>setDraftFor(activeScope.current,update)
 const adoptNewSession=(sessionId:string,submitted:string)=>{
  migrateDraft(drafts.current,sessionId,submitted,activeScope.current==='')
  if(activeScope.current==='')updateValue(drafts.current.get('')??'')
 }
 return [value,setDraft,adoptNewSession,setDraftFor]
}
