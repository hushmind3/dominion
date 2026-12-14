import {useState} from 'react'
import {post} from '../api'
import {useLocale} from '../i18n'
import {Button,SelectInput,TextArea} from './Primitives'
import {Notice} from './UI'
import {type SdkRun} from '../utils/sdkIntegration'
import {sdkSteeringAllowed,steeringBytes} from '../utils/intelligenceView'
import {tx} from '../i18n/uiExtra'
export function SdkSteering({run,disabled,onChanged}:{run:SdkRun;disabled:boolean;onChanged:()=>Promise<unknown>}){
 useLocale()
 const [instruction,setInstruction]=useState(''),[mode,setMode]=useState('append'),[busy,setBusy]=useState(false),[error,setError]=useState(''),[notice,setNotice]=useState('')
 const eligible=sdkSteeringAllowed(run),bytes=steeringBytes(instruction)
 const submit=async()=>{
  if(!eligible||disabled||busy||!bytes||bytes>4000)return
  if(mode==='replace'&&!window.confirm(tx('sdksteer.replace.the.existing.goal.completed.2b7194')))return
  setBusy(true);setError('');setNotice('')
  try{const result=await post<{revision:number;appliesAt:string}>('/api/sdk/runs/'+encodeURIComponent(run.id)+'/steer',{instruction:instruction.trim(),mode});setNotice(tx('sdksteer.accepted.for.the.next.native.a5acbe')+' · '+result.revision);setInstruction('')}
  catch(e){setError((e as Error).message)}
  finally{await onChanged();setBusy(false)}
 }
 return <div className="mt-3 grid gap-2 rounded-lg border border-divider p-3 text-xs">
  <strong>{tx('sdksteer.steer.this.run.64f5e2')}</strong>
  {(run.steering||[]).map(d=><div key={d.revision} className="rounded bg-surface-warm p-2"><strong>#{d.revision} · {d.mode==='replace'?tx('sdksteer.replace.2f1d5a'):tx('sdksteer.append.66a89d')}</strong><p className="whitespace-pre-wrap break-words">{d.instruction}</p></div>)}
  {eligible?<form className="grid gap-2" onSubmit={e=>{e.preventDefault();void submit()}}>
   <SelectInput aria-label={tx('sdksteer.instruction.mode.5c93b0')} value={mode} onChange={e=>setMode(e.target.value)}><option value="append">{tx('sdksteer.append.66a89d')}</option><option value="replace">{tx('sdksteer.replace.805e56')}</option></SelectInput>
   <TextArea aria-label={tx('sdksteer.new.instruction.876c6a')} value={instruction} onChange={e=>setInstruction(e.target.value)} maxLength={4000}/>
   <span>{bytes}/4000 bytes · {(run.steering||[]).length}/8</span><Button type="submit" size="sm" disabled={disabled||busy||!bytes||bytes>4000}>{tx('sdksteer.submit.instruction.3e8e04')}</Button>
  </form>:<p>{tx('sdksteer.steering.is.unavailable.in.this.bf4db0')}</p>}
  <Notice message={error}/>{notice&&<p role="status">{notice}</p>}
 </div>
}
