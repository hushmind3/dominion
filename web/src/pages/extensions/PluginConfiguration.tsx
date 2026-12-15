import {useEffect,useState} from 'react'
import {Button,PresetChoice,TextInput,SelectInput} from '../../components/Primitives'
import {FormField,Notice,useRemote} from '../../components/UI'
import {post} from '../../api'
import {useLocale} from '../../i18n'
import {tx} from '../../i18n/uiExtra'
type Schema={type?:string;title?:string;description?:string;properties?:Record<string,Schema>;enum?:unknown[];writeOnly?:boolean;format?:string;minimum?:number;maximum?:number;default?:number}
// Consumer connection settings (loop16): connect/allow and named presets
// only. A schema number never becomes a typed number, and raw JSON never
// reaches the screen; complex values stay as the operator shipped them.
export function PluginConfiguration({id,onChanged}:{id:string;onChanged:()=>void}){
 useLocale();const path='/api/plugins/host/plugin/'+encodeURIComponent(id)+'/config'
 const source=useRemote<{config:Record<string,unknown>;schema?:Schema}>(path,{config:{}})
 const [draft,setDraft]=useState<Record<string,unknown>>({}),[busy,setBusy]=useState(false),[error,setError]=useState(''),[saved,setSaved]=useState(false)
 useEffect(()=>{setDraft(source.value.config)},[source.value])
 const fields=source.value.schema?.properties||Object.fromEntries(Object.keys(draft).map(key=>[key,{type:typeof draft[key]}]))
 return <section className="my-6 rounded-2xl border border-divider bg-white p-5" aria-label={tx('plugconf.connection.settings.207705')}><h2 className="mb-4 text-lg font-semibold">{tx('plugconf.connection.settings.207705')}</h2><Notice message={error||source.error} onRetry={()=>void source.reload()}/>
  <div className="grid gap-4">{Object.entries(fields).map(([key,schema])=><SchemaField key={key} name={schema.title||key} schema={schema} value={draft[key]} onChange={value=>setDraft(previous=>({...previous,[key]:value}))}/>)}</div>
  {!source.loading&&!Object.keys(fields).length&&!source.error&&<p className="text-sm text-muted">{tx('plugconf.nothing.to.set.up.it.2e5edd')}</p>}
  <div className="mt-5 flex items-center gap-3"><Button disabled={busy||source.loading||Boolean(source.error)||!Object.keys(fields).length} onClick={async()=>{setBusy(true);setError('');setSaved(false);try{await post(path,{config:draft});setSaved(true);onChanged()}catch(e){setError((e as Error).message)}finally{setBusy(false)}}}>{tx('skilllib.save.7c93b7')}</Button>{saved&&<p role="status" className="text-sm text-status-success">{tx('mcpplug.saved.9f168b')}</p>}</div>
 </section>
}
function SchemaField({name,schema,value,onChange}:{name:string;schema:Schema;value:unknown;onChange:(value:unknown)=>void}){
 if(schema.properties)return <fieldset className="grid gap-3 rounded-xl border border-divider p-4"><legend className="px-2 text-sm font-semibold">{name}</legend>{Object.entries(schema.properties).map(([key,child])=><SchemaField key={key} name={child.title||key} schema={child} value={(value as Record<string,unknown>)?.[key]} onChange={next=>onChange({...((value||{}) as Record<string,unknown>),[key]:next})}/>)}</fieldset>
 if(schema.enum)return <FormField label={name} hint={schema.description}><SelectInput value={String(value??'')} onChange={e=>onChange(schema.enum?.find(item=>String(item)===e.target.value))}><option value=""/>{schema.enum.map(option=><option key={String(option)} value={String(option)}>{String(option)}</option>)}</SelectInput></FormField>
 if(schema.type==='boolean')return <FormField label={name} hint={schema.description}><PresetChoice ariaLabel={name} value={value===true?'allow':'deny'} onChange={next=>onChange(next==='allow')} options={[{value:'allow',label:tx('plugconf.allow.e085ee')},{value:'deny',label:tx('plugconf.off.061136')}]}/></FormField>
 if(schema.type==='number'||schema.type==='integer'){
  const current=typeof value==='number'?value:typeof schema.default==='number'?schema.default:undefined
  const low=schema.minimum??(current!==undefined?Math.min(current,current/2):0)
  const high=schema.maximum??(current!==undefined?Math.max(current,current*2):low+1)
  const mid=schema.default??(low+high)/2
  const round=(n:number)=>schema.type==='integer'?Math.round(n):n
  const presets=[{value:String(round(low)),label:tx('plugconf.less.211732')},{value:String(round(mid)),label:tx('plugconf.normal.a3a2fe')},{value:String(round(high)),label:tx('plugconf.more.9001fb')}]
  if(current!==undefined&&!presets.some(p=>Number(p.value)===current))presets.unshift({value:String(current),label:tx('plugconf.current.830ba3')})
  return <FormField label={name} hint={schema.description}><PresetChoice ariaLabel={name} value={current===undefined?'':String(current)} onChange={next=>onChange(Number(next))} options={presets}/></FormField>
 }
 if(schema.type==='array'||schema.type==='object')return <FormField label={name} hint={schema.description}><p className="text-sm text-muted">{tx('plugconf.set.automatically.nothing.to.choose.d0344c')}</p></FormField>
 return <FormField label={name} hint={schema.description}><TextInput type={schema.writeOnly||schema.format==='password'?'password':'text'} autoComplete="off" value={String(value??'')} onChange={e=>onChange(e.target.value)}/></FormField>
}
