import {useState} from 'react'
import {get} from '../../api'
import {t} from '../../i18n'

type SourceMessage={id:string;role?:string;content?:unknown;created_at?:string;metadata?:{attachments?:Array<{id?:string;name?:string}>}}
type SourceResult={message:SourceMessage}

/** Lazily loads a checksum-verified original only when the user opens it. */
export function SourceEvidence({ids}:{ids:string[]}){
 const [loaded,setLoaded]=useState<Record<string,SourceMessage>>({})
 const [loading,setLoading]=useState<Record<string,boolean>>({})
 const [errors,setErrors]=useState<Record<string,string>>({})
 const load=async(id:string)=>{
  if(loaded[id]||loading[id])return
  setLoading(current=>({...current,[id]:true}))
  try{const result=await get<SourceResult>('/api/memory/sources/'+encodeURIComponent(id));setLoaded(current=>({...current,[id]:result.message}));setErrors(current=>({...current,[id]:''}))}
  catch(error){setErrors(current=>({...current,[id]:(error as Error).message||t('memory.sourceUnavailable')}))}
  finally{setLoading(current=>({...current,[id]:false}))}
 }
 if(!ids.length)return null
 return <div className="grid gap-2">
  {ids.map(id=><details key={id} className="rounded-lg border border-divider p-2" onToggle={event=>{if(event.currentTarget.open)void load(id)}}>
   <summary className="cursor-pointer break-all font-medium">{t('memory.openSource')} · {id}</summary>
   {loading[id]&&<p className="mt-2">{t('memory.loading')}</p>}
   {errors[id]&&<p role="alert" className="mt-2 text-status-danger">{errors[id]}</p>}
   {loaded[id]&&<div className="mt-2 grid gap-2">
    <p>{loaded[id].role||'source'}{loaded[id].created_at?' · '+loaded[id].created_at:''}</p>
    <pre className="max-h-72 overflow-auto whitespace-pre-wrap break-words rounded bg-surface-active p-2">{typeof loaded[id].content==='string'?loaded[id].content:JSON.stringify(loaded[id].content??'',null,2)}</pre>
    {loaded[id].metadata?.attachments?.map((file,index)=>file.id&&<a key={file.id} className="text-brand-warm underline" href={'/api/attachments/'+encodeURIComponent(file.id)+'/content'} target="_blank" rel="noreferrer">{file.name||t('memory.attachment')} #{index+1}</a>)}
   </div>}
  </details>)}
 </div>
}
