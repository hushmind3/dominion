import {useEffect,useState} from 'react'
import {BookText,Check,Copy,FileText,RefreshCw,Save,ShieldCheck,RotateCcw} from 'lucide-react'
import {get,post,type Agent,type ChatSession,koreanReasoningEnabled} from '../../api'
import {Button,TextArea,TextInput,SelectInput} from '../../components/Primitives'
import {FormField,Notice,Panel,Subheading,useRemote} from '../../components/UI'
import {useLocale} from '../../i18n'
import {tx} from '../../i18n/uiExtra'

type OwnerSettings={id:string;instructions:string;enabled:boolean}
type PromptPreview={
 systemPrompt:string;dynamicContext:string;systemChars:number;systemTokensEstimated:number;
 contextChars:number;contextTokensEstimated:number;agentId?:string|null;agentName?:string|null;
 ownerEnabled:boolean;sampleInput:string;sessionId?:string|null;
 ownOverrideActive:boolean;ownOverrideText?:string|null;effectiveOverrideScope?:'agent'|'global'|null;
}

/** A view of the real chat system-prompt compiler, not a separate prompt
 * registry. Editable text is saved to the existing owner/agent records. */
export function SystemPromptPanel(){
 useLocale()
 const agents=useRemote<Agent[]>('/api/agents',[])
 const sessions=useRemote<ChatSession[]>('/api/sessions',[])
 const [agentId,setAgentId]=useState('')
 const [sessionId,setSessionId]=useState('')
 const [owner,setOwner]=useState<OwnerSettings|null>(null)
 const [ownerDraft,setOwnerDraft]=useState('')
 const [ownerEnabled,setOwnerEnabled]=useState(true)
 const [personaDraft,setPersonaDraft]=useState('')
 const [queryDraft,setQueryDraft]=useState(tx('sysprompt.a.general.question.6e963a'))
 const [previewQuery,setPreviewQuery]=useState(tx('sysprompt.a.general.question.6e963a'))
 const [toolsEnabled,setToolsEnabled]=useState(true)
 const [koreanReasoning,setKoreanReasoning]=useState(koreanReasoningEnabled)
 const [preview,setPreview]=useState<PromptPreview|null>(null)
 const [previewError,setPreviewError]=useState('')
 const [loadError,setLoadError]=useState('')
 const [ownerNotice,setOwnerNotice]=useState('')
 const [personaNotice,setPersonaNotice]=useState('')
 const [fullDraft,setFullDraft]=useState('')
 const [fullDirty,setFullDirty]=useState(false)
 const [fullNotice,setFullNotice]=useState('')
 const [busy,setBusy]=useState(false)
 const [loading,setLoading]=useState(true)
 const [previewLoading,setPreviewLoading]=useState(false)
 const [revision,setRevision]=useState(0)
 const selectedAgent=agents.value.find(a=>a.id===agentId)
 const privateSessions=sessions.value.filter(s=>!s.roomId)
 useEffect(()=>{
  let alive=true
  get<OwnerSettings>('/api/settings/assistant').then(settings=>{
   if(!alive)return
   setOwner(settings);setOwnerDraft(settings.instructions||'');setOwnerEnabled(settings.enabled!==false)
  }).catch(error=>{if(alive)setLoadError((error as Error).message)})
   .finally(()=>{if(alive)setLoading(false)})
  return()=>{alive=false}
 },[])
 // The shared/global scope is a deliberate option. Loading agents must not
 // silently switch a selected shared prompt to the first agent.
 useEffect(()=>{setPersonaDraft(selectedAgent?.systemPrompt||'');setPersonaNotice('')},[agentId,selectedAgent?.systemPrompt])
 useEffect(()=>{setFullDirty(false);setFullNotice('');setFullDraft('')},[agentId,sessionId])
 useEffect(()=>{
  if(preview&&!fullDirty)setFullDraft(preview.ownOverrideText??preview.systemPrompt)
 },[preview,fullDirty])
 useEffect(()=>{
  const controller=new AbortController()
  const params=new URLSearchParams({input:previewQuery,toolsEnabled:String(toolsEnabled),koreanReasoning:String(koreanReasoning)})
  if(agentId)params.set('agentId',agentId)
  if(sessionId)params.set('sessionId',sessionId)
  setPreview(null);setPreviewError('');setPreviewLoading(true)
  get<PromptPreview>('/api/settings/system-prompt/preview?'+params.toString(),controller.signal)
   .then(result=>{if(!controller.signal.aborted)setPreview(result)})
   .catch(error=>{if(!controller.signal.aborted)setPreviewError((error as Error).message)})
   .finally(()=>{if(!controller.signal.aborted)setPreviewLoading(false)})
  return()=>controller.abort()
 },[agentId,sessionId,previewQuery,toolsEnabled,koreanReasoning,revision])
 const changedOwner=owner!==null&&(ownerDraft!==owner.instructions||ownerEnabled!==owner.enabled)
 const changedPersona=selectedAgent!==undefined&&personaDraft!==selectedAgent.systemPrompt
 const saveOwner=async()=>{
  if(busy||!changedOwner)return
  setBusy(true);setLoadError('');setOwnerNotice('')
  try{
   const saved=await post<OwnerSettings>('/api/settings/assistant',{instructions:ownerDraft,enabled:ownerEnabled})
   setOwner(saved);setOwnerDraft(saved.instructions);setOwnerEnabled(saved.enabled!==false)
   setRevision(n=>n+1);setOwnerNotice(tx('sysprompt.shared.instructions.saved.for.subsequent.turns.bd14f9'))
  }catch(error){setLoadError((error as Error).message)}
  finally{setBusy(false)}
 }
 const savePersona=async()=>{
  if(!changedPersona||busy||!selectedAgent)return
  setBusy(true);setLoadError('');setPersonaNotice('')
  try{
   const current=(await get<Agent[]>('/api/agents')).find(a=>a.id===agentId)
   if(!current)throw Error(tx('sysprompt.agent.not.found.157b19'))
   await post('/api/agents',{...current,systemPrompt:personaDraft})
   await agents.reload()
   setRevision(n=>n+1)
   setPersonaNotice(tx('sysprompt.agent.instructions.saved.1c4621'))
  }catch(error){setLoadError((error as Error).message)}
  finally{setBusy(false)}
 }
 const saveFullPrompt=async()=>{
  if(busy||!fullDirty||fullDraft.length>32000)return
  setBusy(true);setLoadError('');setFullNotice('')
  try{
   await post('/api/settings/system-prompt/override',{
    ...(agentId?{agentId}:{}),prompt:fullDraft
   })
   setFullDirty(false);setRevision(x=>x+1)
   setFullNotice(tx('sysprompt.saved.the.exact.text.will.be.ea9a09'))
  }catch(error){setLoadError((error as Error).message)}
  finally{setBusy(false)}
 }
 const resetFullPrompt=async()=>{
  if(busy||!preview?.ownOverrideActive)return
  if(!window.confirm(tx('sysprompt.remove.this.custom.prompt.and.return.a12c37')))return
  setBusy(true);setLoadError('');setFullNotice('')
  try{
   await post('/api/settings/system-prompt/override',{
    ...(agentId?{agentId}:{}),prompt:null
   })
   setFullDirty(false);setRevision(x=>x+1)
   setFullNotice(tx('sysprompt.custom.prompt.reset.2331aa'))
  }catch(error){setLoadError((error as Error).message)}
  finally{setBusy(false)}
 }
 const copyPrompt=async()=>{
  if(!preview)return
  try{await navigator.clipboard.writeText(fullDraft);setFullNotice(tx('sysprompt.draft.system.prompt.copied.678bef'))}
  catch(error){setLoadError((error as Error).message)}
 }
 return (
  <div className="grid grid-cols-1 items-start gap-5 xl:grid-cols-[minmax(0,1fr)_minmax(0,1.15fr)]">
   <div className="grid min-w-0 gap-5">
    <Panel className="min-w-0 p-5">
     <Subheading title={tx('sysprompt.full.system.prompt.cd3bb5')}/>
     <p className="mb-3 text-xs leading-5 text-muted">
      {tx('sysprompt.edit.or.clear.the.real.system.fee497')}
     </p>
     <FormField label={tx('sysprompt.agent.scope.f0fc7f')}>
      <SelectInput value={agentId} disabled={busy}
       onChange={e=>{
        if(fullDirty&&!window.confirm(tx('sysprompt.discard.unsaved.changes.e9f817')))return
        setAgentId(e.target.value)
       }}>
       <option value="">{tx('sysprompt.shared.all.private.chats.af4a1d')}</option>
       {agents.value.map(agent=><option value={agent.id} key={agent.id}>{agent.name}</option>)}
      </SelectInput>
     </FormField>
     <div className="mt-3 grid grid-cols-1 gap-2 sm:grid-cols-2">
      <FormField label={tx('sysprompt.preview.conversation.9d8025')}>
       <SelectInput value={sessionId}
        onChange={e=>{
         if(fullDirty&&!window.confirm(tx('sysprompt.discard.unsaved.changes.e9f817')))return
         setSessionId(e.target.value)
        }}>
        <option value="">{tx('sysprompt.new.private.chat.7f9c36')}</option>
        {privateSessions.map(session=><option key={session.id} value={session.id}>{session.title||session.id}</option>)}
       </SelectInput>
      </FormField>
      <FormField label={tx('sysprompt.sample.question.95ec76')}>
       <TextInput maxLength={512} value={queryDraft}
        onChange={e=>setQueryDraft(e.target.value)}/>
      </FormField>
     </div>
     <div className="mt-3 flex flex-wrap items-center gap-3 text-xs text-ink-muted">
      <label className="flex items-center gap-1.5">
       <input type="checkbox" checked={toolsEnabled} onChange={e=>setToolsEnabled(e.target.checked)}/>
       {tx('sysprompt.assume.tools.available.7fbbf1')}
      </label>
      <label className="flex items-center gap-1.5">
       <input type="checkbox" checked={koreanReasoning} onChange={e=>setKoreanReasoning(e.target.checked)}/>
       {tx('sysprompt.korean.reasoning.66cae6')}
      </label>
      <Button variant="secondary" disabled={!queryDraft.trim()||queryDraft.length>512}
       onClick={()=>{setPreviewQuery(queryDraft.trim());setRevision(x=>x+1)}}>
       <RefreshCw size={14}/>{tx('sysprompt.rebuild.preview.7f2d75')}
      </Button>
     </div>
     <Notice message={previewError||loadError||agents.error||sessions.error}/>
     {previewLoading&&<p className="mt-3 text-xs text-muted">{tx('sysprompt.loading.prompt.1121f4')}</p>}
     {preview&&(
      <div className="mt-4">
       <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
        <label className="flex items-center gap-2 text-sm font-semibold">
         <FileText size={15}/>{tx('sysprompt.model.facing.system.text.2b8231')}
        </label>
        <Button variant="secondary" onClick={()=>void copyPrompt()}>
         <Copy size={14}/>{tx('remotework.copy.af74f7')}
        </Button>
       </div>
       <TextArea rows={13} className="min-h-[290px] w-full font-mono text-xs leading-6"
        value={fullDraft} disabled={busy}
        aria-label={tx('sysprompt.edit.full.system.prompt.699ec4')}
        onChange={e=>{setFullDraft(e.target.value);setFullDirty(true);setFullNotice('')}}/>
       <p className="mt-2 text-xs text-muted">
        {tx('sysprompt.without.an.override.the.compiler.generates.064771')}
       </p>
       <div className="mt-3 flex flex-wrap items-center justify-between gap-2">
        <span className="text-xs text-muted">
         {fullDraft.length.toLocaleString()} / 32,000 · {tx('sysprompt.current.estimate.946622')} {preview.systemTokensEstimated.toLocaleString()} tokens
        </span>
        <div className="flex flex-wrap gap-2">
         <Button variant="secondary" disabled={busy||!preview.ownOverrideActive}
          onClick={()=>void resetFullPrompt()}>
          <RotateCcw size={14}/>{tx('sysprompt.restore.default.cd98ea')}
         </Button>
         <Button disabled={busy||!fullDirty||fullDraft.length>32000}
          onClick={()=>void saveFullPrompt()}>
          <Save size={14}/>{tx('sysprompt.save.prompt.2f0af5')}
         </Button>
        </div>
       </div>
       {fullNotice&&<p role="status" className="mt-3 text-xs text-status-success">{fullNotice}</p>}
       {preview.effectiveOverrideScope==='global'&&agentId!==''&&!preview.ownOverrideActive&&(
        <p className="mt-2 text-xs text-muted">{tx('sysprompt.shared.override.is.active.saving.here.eeeebd')}</p>
       )}
       <details className="mt-4 rounded-xl border border-divider bg-surface p-3">
        <summary className="flex cursor-pointer items-center gap-2 text-sm font-semibold">
         <BookText size={14}/>{tx('sysprompt.separate.retrieved.memory.and.context.497c1c')}
        </summary>
        <p className="my-2 text-xs text-muted">
         {preview.contextChars.toLocaleString()}{tx('sysprompt.characters.dc42c8')} · {tx('sysprompt.text.fb3c6e')} {preview.contextTokensEstimated.toLocaleString()} tokens
        </p>
        <pre className="max-h-[360px] overflow-auto whitespace-pre-wrap break-words rounded-lg bg-white p-3 font-mono text-xs">
         {preview.dynamicContext||tx('sysprompt.no.retrieved.context.9861ba')}
        </pre>
       </details>
       <p className="mt-2 text-xs leading-5 text-muted">
        {tx('sysprompt.a.full.override.replaces.built.in.11e0b5')}
       </p>
      </div>
     )}
    </Panel>
   </div>
   <div className="grid min-w-0 gap-5">
    <Panel className="min-w-0 p-5">
     <Subheading title={tx('sysprompt.shared.owner.instructions.523337')}/>
     <label className="mb-3 flex items-center gap-2 text-sm text-ink-muted">
      <input type="checkbox" checked={ownerEnabled} disabled={loading||busy}
       onChange={e=>setOwnerEnabled(e.target.checked)}/>
      {tx('sysprompt.enable.shared.instructions.fe4a51')}
     </label>
     <FormField label={tx('sysprompt.shared.instructions.52034e')}>
      <TextArea rows={7} value={ownerDraft} disabled={loading||busy}
       onChange={e=>setOwnerDraft(e.target.value)}/>
     </FormField>
     <div className="mt-3 flex justify-end">
      <Button disabled={loading||busy||!changedOwner||ownerDraft.length>16000}
       onClick={()=>void saveOwner()}><Save size={14}/>{tx('sysprompt.save.shared.instructions.8bba37')}</Button>
     </div>
     {ownerNotice&&<p role="status" className="mt-2 text-xs text-status-success">{ownerNotice}</p>}
    </Panel>
    <Panel className="min-w-0 p-5">
     <Subheading title={tx('sysprompt.agent.instructions.07101b')}/>
     <FormField label={tx('sysprompt.selected.agent.instructions.ad185a')}>
      <TextArea rows={9} value={personaDraft} disabled={busy||!selectedAgent}
       onChange={e=>setPersonaDraft(e.target.value)}/>
     </FormField>
     <div className="mt-3 flex justify-end">
      <Button disabled={busy||!changedPersona}
       onClick={()=>void savePersona()}><Save size={14}/>{tx('sysprompt.save.agent.54b756')}</Button>
     </div>
     {personaNotice&&<p role="status" className="mt-2 text-xs text-status-success">{personaNotice}</p>}
     <p className="mt-3 text-xs leading-5 text-muted">
      {tx('sysprompt.an.active.full.prompt.override.replaces.172a1f')}
     </p>
    </Panel>
   </div>
  </div>
 )
}
