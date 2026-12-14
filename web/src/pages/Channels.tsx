import {useMemo,useState} from 'react'
import {Activity,Filter,Search,ShieldCheck,X} from 'lucide-react'
import {Button,TextInput} from '../components/Primitives'
import {del,post} from '../api'
import {Notice,Panel,useRemote,SuccessNotice} from '../components/UI'
import {t,useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'
import {ChannelCard,ChannelEditor,type Editor} from './channels/ChannelPanels'
import {
 type ChannelEntry,type ChannelBinding,type ChannelDraft,channelsByKind,
 visibleChannelCatalog,channelDraftMissing,
} from '../utils/connectionState'

// Channels live under Agents (blueprint §3.2): only channels that are
// actually available are listed, never planned ones.
const groups=[
 {id:'all',name:'conn.group.all'},
 {id:'messaging',name:'conn.group.messaging'},
 {id:'workplace',name:'conn.group.workplace'},
 {id:'community',name:'conn.group.community'},
 {id:'decentralized',name:'conn.group.decentralized'},
] as const

export function ChannelsPanel({embedded=false}:{embedded?:boolean}={}){
 useLocale()
 const registry=useRemote<ChannelEntry[]>('/api/channels/catalog',[])
 const channels=useRemote<ChannelBinding[]>('/api/channels',[])
 const agents=useRemote<any[]>('/api/agents',[])
 const rooms=useRemote<any[]>('/api/rooms',[])
 const providers=useRemote<any[]>('/api/providers',[])
 const [query,setQuery]=useState('')
 const [category,setCategory]=useState('all')
 const [onlyConfigured,setOnlyConfigured]=useState(false)
 const [editor,setEditor]=useState<Editor|null>(null)
 const [error,setError]=useState('')
 const [info,setInfo]=useState('')
 const [probe,setProbe]=useState<Record<string,string>>({})
 const [probing,setProbing]=useState<string|null>(null)
 const [deleting,setDeleting]=useState<string|null>(null)
 const [saving,setSaving]=useState(false)
 const byKind=useMemo(()=>channelsByKind(channels.value),[channels.value])
 const filtered=useMemo(()=>
  visibleChannelCatalog(registry.value,byKind,query,category,onlyConfigured),
  [registry.value,byKind,query,category,onlyConfigured])
 const connected=channels.value.filter(channel=>channel.status==='connected').length
 const outbound=channels.value.filter(channel=>channel.status==='outbound_ready').length
 const ready=registry.value.filter(entry=>entry.available).length
 const openEditor=(entry:ChannelEntry,existing?:ChannelBinding)=>{
  if(!entry.available)return
  const record:ChannelDraft=existing?{...existing}:{
   name:entry.name,kind:entry.id,enabled:false,
   syncRoomMessages:entry.mode==='outbound',mentionOnly:true,
   roomId:'',roomPolicy:'all_or_named',agentId:'',providerId:'',model:'',
  }
  for(const field of entry.fields)if(field.type==='secret')record[field.key]=''
  setEditor({entry,record});setError('');setInfo('')
 }
 const save=async()=>{
  if(!editor||saving||channelDraftMissing(editor.entry,editor.record).length)return
  setSaving(true);setError('')
  try{
   await post('/api/channels',editor.record)
   setEditor(null)
   setInfo(t('conn.dlg.saved',{name:editor.entry.name}))
   await Promise.all([channels.reload(),registry.reload()])
  }catch(e){setError((e as Error).message)}
  finally{setSaving(false)}
 }
 const diagnose=async(id:string)=>{
  if(probing)return
  setProbing(id)
  setProbe(current=>({...current,[id]:t('conn.dlg.diagnosing')}))
  try{
   const result=await post<{verified:boolean;message?:string}>('/api/channels/'+encodeURIComponent(id)+'/diagnose',{})
   setProbe(current=>({...current,[id]:result.verified?t('conn.dlg.verified'):result.message||t('conn.dlg.checkNeeded')}))
   await channels.reload()
  }catch(e){setProbe(current=>({...current,[id]:(e as Error).message}))}
  finally{setProbing(null)}
 }
 const remove=async(channel:ChannelBinding)=>{
  if(deleting||!window.confirm(t('conn.dlg.removeConfirm',{name:channel.name})))return
  setDeleting(channel.id);setError('');setInfo('')
  try{
   await del('/api/channels/'+encodeURIComponent(channel.id))
   setProbe(current=>{const next={...current};delete next[channel.id];return next})
   await channels.reload()
  }catch(e){setError((e as Error).message)}
  finally{setDeleting(null)}
 }
 const header=<div className="mb-3 flex flex-wrap items-center justify-between gap-3">
  <div>
   <h1 className="m-0 text-ui-subtitle font-bold text-ink">{t('conn.title')}</h1>
   <p className="mt-1 text-ui-xs text-muted">{t('conn.description')}</p>
  </div>
  {<Button variant="secondary" disabled={registry.loading||channels.loading}
    onClick={()=>{void registry.reload();void channels.reload();setInfo('');setError('')}}>
   <Activity size={15}/>{t('conn.refresh')}
  </Button>}
 </div>
 return <div className={embedded?'w-full min-w-0':'w-full px-4 py-3'}>
  {!embedded&&header}
  <>
   <p className="mb-3 flex flex-wrap gap-x-4 gap-y-1 text-ui-xs text-muted" role="status">
    <span>{t('conn.platforms')} <strong className="text-ink">{registry.value.length}</strong></span>
    <span>{t('conn.code')} <strong className="text-ink">{ready}</strong></span>
    <span>{t('conn.connected')} <strong className="text-ink">{connected}</strong></span>
    <span>{t('conn.outbound')} <strong className="text-ink">{outbound}</strong></span>
   </p>
   {registry.error&&<Notice message={t('conn.catalogUnavailable')}/>}
   {channels.error&&<Notice message={channels.error}/>}
   {error&&!editor&&<Notice message={error}/>}
   <SuccessNotice>{info}</SuccessNotice>
   <div className="mb-4 grid gap-3">
    <div className="flex min-w-0 items-center gap-2 rounded-xl border border-divider bg-white px-3 py-1">
     <Search size={17} className="shrink-0 text-muted"/>
     <TextInput aria-label={t('conn.search')} className="!border-0 !bg-transparent !shadow-none focus:!ring-0"
      value={query} onChange={e=>setQuery(e.target.value)} placeholder={t('conn.search')}
      onKeyDown={e=>{if(e.key==='Escape')setQuery('')}}/>
     {query&&<Button size="icon" variant="ghost" aria-label={tx('chanpg.clear.search.b6660b')} onClick={()=>setQuery('')}><X size={15}/></Button>}
    </div>
    <div className="flex flex-wrap items-center gap-1.5">
     <Filter size={15} className="mr-1 text-muted"/>
     {groups.map(group=><Button key={group.id} size="sm"
      variant={category===group.id?'primary':'ghost'} onClick={()=>setCategory(group.id)}>
      {t(group.name)}
     </Button>)}
     <span className="mx-1 h-5 border-l border-divider"/>
     <Button size="sm" variant={onlyConfigured?'primary':'secondary'}
      onClick={()=>setOnlyConfigured(current=>!current)} aria-pressed={onlyConfigured}>
      {tx('chanpg.configured.only.ce3c93')}
     </Button>
     <span aria-live="polite" className="ml-auto text-ui-tiny text-muted">{filtered.length} / {registry.value.length}</span>
    </div>
   </div>
   <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
    {filtered.map(entry=><ChannelCard key={entry.id} entry={entry}
     bindings={byKind.get(entry.id.toLowerCase())||[]} rooms={rooms.value}
     probe={probe} probing={probing} deleting={deleting}
     onEdit={openEditor} onCreate={openEditor} onDiagnose={id=>{void diagnose(id)}}
     onRemove={channel=>{void remove(channel)}}/>)}
   </div>
   {!filtered.length&&<Panel><div className="flex flex-col items-center justify-center gap-3 p-5 text-center">
    <Search size={23} className="text-muted"/>
    <strong className="text-sm text-ink-soft">{t('conn.noResults')}</strong>
    <Button size="sm" variant="secondary" onClick={()=>{setQuery('');setCategory('all');setOnlyConfigured(false)}}>
     {tx('chanpg.reset.filters.5f9c87')}
    </Button>
   </div></Panel>}
   <Panel className="mt-4 flex items-start gap-3 rounded-xl border border-brand-wash bg-brand-subtle p-4 text-xs leading-5">
    <ShieldCheck size={20} className="shrink-0 text-brand-hover"/>
    <div><strong>{t('conn.noteTitle')}</strong><p className="mt-1">{t('conn.note')}</p></div>
   </Panel>
  </>
  {editor&&<ChannelEditor editor={editor} saving={saving} error={error}
   rooms={rooms.value} agents={agents.value} providers={providers.value}
   onClose={()=>{if(!saving){setEditor(null);setError('')}}}
   onSave={()=>{void save()}}
   onUpdate={record=>setEditor(current=>current?{...current,record}:current)}/>}
 </div>
}
