import {useState} from 'react'
import {del,get,post} from '../../api'
import {Button,TextInput,TextArea,SelectInput} from '../../components/Primitives'
import {Folded,FormField,Notice} from '../../components/UI'
import {useLocale} from '../../i18n'
import type {Connection} from './catalog/usePluginDirectory'
import {tx} from '../../i18n/uiExtra'
export function McpPluginSettings({connection,onChanged,onRemoved}:{connection:Connection;onChanged:()=>void;onRemoved?:()=>void}){
 useLocale()
 const [record,setRecord]=useState(connection),[args,setArgs]=useState(connection.args?.join('\n')||''),[token,setToken]=useState(''),[busy,setBusy]=useState(false),[error,setError]=useState(''),[notice,setNotice]=useState('')
 const act=async(fn:()=>Promise<void>)=>{if(busy)return;setBusy(true);setError('');try{await fn();onChanged()}catch(e){setError((e as Error).message)}finally{setBusy(false)}}
 const save=async(enabled=record.enabled)=>{const saved=await post<Connection>('/api/mcp',{id:record.id,name:record.name,transport:record.transport||(record.packageName?'stdio':'http'),url:record.url,command:record.command||(record.packageName?'npx':undefined),args:args?args.split('\n').filter(Boolean):record.packageName?['-y',record.packageName]:[],enabled,...(token?{token}:{})});setRecord(saved);setToken('');setNotice(tx('mcpplug.saved.9f168b'))}
 return <section aria-label={tx('mcpplug.plugin.connection.settings.0d84fa')} className="grid gap-4">
  <Notice message={error}/>{notice&&<p role="status" className="text-sm text-status-success">{notice}</p>}
  {record.id&&<div className="flex gap-2"><Button disabled={busy} onClick={()=>void act(()=>save(!record.enabled))}>{record.enabled?(tx('algo.disable.9b81f6')):(tx('skilllib.enable.f0c476'))}</Button><Button variant="ghost" disabled={busy} onClick={()=>void act(async()=>{await del('/api/mcp/'+encodeURIComponent(record.id!));onRemoved?.()})}>{tx('skilllib.remove.d4be5a')}</Button><Button variant="ghost" disabled={busy||!record.enabled} onClick={()=>void act(async()=>{const tools=await get<{server:string}[]>('/api/mcp/discover');setNotice(tools.some(tool=>tool.server===record.name)?tx('stage32.connected'):tx('stage32.not.connected'))})}>{tx('mcpplug.check.connection.2c29b2')}</Button></div>}
  <FormField label={tx('skilllib.name.b863ae')}><TextInput value={record.name||''} onChange={e=>setRecord({...record,name:e.target.value})}/></FormField>
  <Folded label={tx('plugcat.connection.details.ab30a5')}><div className="mt-3 grid gap-4">
  <FormField label={tx('mcpplug.connection.method.7fcc36')}><SelectInput value={record.transport||'http'} onChange={e=>setRecord({...record,transport:e.target.value as 'http'|'stdio'})}><option value="http">HTTP</option><option value="stdio">STDIO</option></SelectInput></FormField>
  {record.transport==='stdio'?<><FormField label={tx('mcpplug.executable.cc5317')}><TextInput value={record.command||''} onChange={e=>setRecord({...record,command:e.target.value})}/></FormField><FormField label={tx('mcpplug.arguments.one.per.line.1e3155')}><TextArea value={args} onChange={e=>setArgs(e.target.value)}/></FormField></>:<><FormField label="URL"><TextInput value={record.url||''} onChange={e=>setRecord({...record,url:e.target.value})}/></FormField><FormField label={tx('mcpplug.access.token.b3872b')}><TextInput type="password" autoComplete="off" value={token} onChange={e=>setToken(e.target.value)} placeholder={tx('mcpplug.leave.blank.to.retain.existing.8aac29')}/></FormField></>}
  </div></Folded>
  <div><Button disabled={busy||!record.name?.trim()} onClick={()=>void act(()=>save())}>{tx('mcpplug.save.settings.e8025b')}</Button></div>
 </section>
}
