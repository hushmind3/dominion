import {useEffect,useState} from 'react'
import {Button,PresetChoice,TextInput,SelectInput} from '../../components/Primitives'
import {FormField,Notice,useRemote} from '../../components/UI'
import {post} from '../../api'
import {useLocale} from '../../i18n'
type Schema={type?:string;title?:string;description?:string;properties?:Record<string,Schema>;enum?:unknown[];writeOnly?:boolean;format?:string;minimum?:number;maximum?:number;default?:number}
// Consumer connection settings (loop16): connect/allow and named presets
// only. A schema number never becomes a typed number, and raw JSON never
// reaches the screen; complex values stay as the operator shipped them.
export function PluginConfiguration({id,onChanged}:{id:string;onChanged:()=>void}){
 const en=useLocale()==='en',path='/api/plugins/host/plugin/'+encodeURIComponent(id)+'/config'
 const source=useRemote<{config:Record<string,unknown>;schema?:Schema}>(path,{config:{}})
 const [draft,setDraft]=useState<Record<string,unknown>>({}),[busy,setBusy]=useState(false),[error,setError]=useState(''),[saved,setSaved]=useState(false)
 useEffect(()=>{setDraft(source.value.config)},[source.value])
 const fields=source.value.schema?.properties||Object.fromEntries(Object.keys(draft).map(key=>[key,{type:typeof draft[key]}]))
 return <section className="my-6 rounded-2xl border border-divider bg-white p-5" aria-label={en?'Connection settings':'연결 설정'}><h2 className="mb-4 text-lg font-semibold">{en?'Connection settings':'연결 설정'}</h2><Notice message={error||source.error} onRetry={()=>void source.reload()}/>
  <div className="grid gap-4">{Object.entries(fields).map(([key,schema])=><SchemaField key={key} en={en} name={schema.title||key} schema={schema} value={draft[key]} onChange={value=>setDraft(previous=>({...previous,[key]:value}))}/>)}</div>
  {!source.loading&&!Object.keys(fields).length&&!source.error&&<p className="text-sm text-muted">{en?'Nothing to set up. It works as connected.':'따로 정할 게 없어요. 연결한 그대로 동작합니다.'}</p>}
  <div className="mt-5 flex items-center gap-3"><Button disabled={busy||source.loading||Boolean(source.error)||!Object.keys(fields).length} onClick={async()=>{setBusy(true);setError('');setSaved(false);try{await post(path,{config:draft});setSaved(true);onChanged()}catch(e){setError((e as Error).message)}finally{setBusy(false)}}}>{en?'Save':'저장'}</Button>{saved&&<p role="status" className="text-sm text-status-success">{en?'Saved':'저장했어요.'}</p>}</div>
 </section>
}
function SchemaField({en,name,schema,value,onChange}:{en:boolean;name:string;schema:Schema;value:unknown;onChange:(value:unknown)=>void}){
 if(schema.properties)return <fieldset className="grid gap-3 rounded-xl border border-divider p-4"><legend className="px-2 text-sm font-semibold">{name}</legend>{Object.entries(schema.properties).map(([key,child])=><SchemaField key={key} en={en} name={child.title||key} schema={child} value={(value as Record<string,unknown>)?.[key]} onChange={next=>onChange({...((value||{}) as Record<string,unknown>),[key]:next})}/>)}</fieldset>
 if(schema.enum)return <FormField label={name} hint={schema.description}><SelectInput value={String(value??'')} onChange={e=>onChange(schema.enum?.find(item=>String(item)===e.target.value))}><option value=""/>{schema.enum.map(option=><option key={String(option)} value={String(option)}>{String(option)}</option>)}</SelectInput></FormField>
 if(schema.type==='boolean')return <FormField label={name} hint={schema.description}><PresetChoice ariaLabel={name} value={value===true?'allow':'deny'} onChange={next=>onChange(next==='allow')} options={[{value:'allow',label:en?'Allow':'허용'},{value:'deny',label:en?'Off':'안 함'}]}/></FormField>
 if(schema.type==='number'||schema.type==='integer'){
  const current=typeof value==='number'?value:typeof schema.default==='number'?schema.default:undefined
  const low=schema.minimum??(current!==undefined?Math.min(current,current/2):0)
  const high=schema.maximum??(current!==undefined?Math.max(current,current*2):low+1)
  const mid=schema.default??(low+high)/2
  const round=(n:number)=>schema.type==='integer'?Math.round(n):n
  const presets=[{value:String(round(low)),label:en?'Less':'적게'},{value:String(round(mid)),label:en?'Normal':'보통'},{value:String(round(high)),label:en?'More':'많이'}]
  if(current!==undefined&&!presets.some(p=>Number(p.value)===current))presets.unshift({value:String(current),label:en?'Current':'지금 값'})
  return <FormField label={name} hint={schema.description}><PresetChoice ariaLabel={name} value={current===undefined?'':String(current)} onChange={next=>onChange(Number(next))} options={presets}/></FormField>
 }
 if(schema.type==='array'||schema.type==='object')return <FormField label={name} hint={schema.description}><p className="text-sm text-muted">{en?'Set automatically. Nothing to choose.':'자동으로 맞춰요. 고를 게 없습니다.'}</p></FormField>
 return <FormField label={name} hint={schema.description}><TextInput type={schema.writeOnly||schema.format==='password'?'password':'text'} autoComplete="off" value={String(value??'')} onChange={e=>onChange(e.target.value)}/></FormField>
}
