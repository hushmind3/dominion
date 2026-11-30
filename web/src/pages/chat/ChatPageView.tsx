import {resolveConversationRoute} from '../../features/conversations/resolveRoute'
import {ConversationComposer,ComposerSendButton} from '../../components/chat/ConversationComposer'
import {ChatWelcome} from '../../components/chat/ChatWelcome'
import {McpQuickConnect} from '../../components/chat/McpQuickConnect'
import {ConversationTargetPicker} from '../../components/chat/ConversationTargetPicker'
import {ConversationSettings} from '../../components/ConversationSettings'
import {ChatMessageView} from '../../components/chat/ChatMessageView'
import {ChatRichText} from '../../components/ChatRichText'
import {usePersistentConversationToggle,usePersistentReasoningEffort,usePersistentKoreanReasoning} from '../../hooks/usePersistentConversationPreference'
import {compatibleConversationEffort,nextReasoningDisplayState} from '../../conversationPreferences'
import {ExecutionPermissionsSetting} from '../../components/ExecutionPermissions'
import {createPortal} from 'react-dom'
import {Button} from '../../components/Primitives'
import {FormEvent,useEffect,useLayoutEffect,useRef,useState,type ChangeEvent,type KeyboardEvent} from 'react'
import {ArrowDown,ArrowRight,ArrowUp,BrainCircuit,Check,ChevronRight,CircleHelp,Copy,Menu,LoaderCircle,Paperclip,ShieldAlert,Sparkles,Square,TerminalSquare,Wrench,X} from 'lucide-react'
import {Agent,Approval,ChatMessage,ChatSession,Provider,del,get,post,resolveApproval,streamChat,uploadAttachment} from '../../api'
import {Action,refresh,useRemote} from '../../components/UI'
import {SlashMenu,slashCandidates,slashCommandLabel,slashCommands,type SlashChoice} from '../../components/SlashMenu'
import {registryLaunch,parseMcpQuickCommand,standardMcpDestination,findInstalledMcp,discoveryForMcp,type InstalledMcp,type RegistryMcp,type McpAvailableTool} from '../../features/mcp/quickCommands'
import {ReasoningSelect,reasoningOptions} from '../../components/ReasoningSelect'
import {useProviderModels} from '../../hooks/useProviderModels'
import {useTranscriptScroll} from '../../hooks/useTranscriptScroll'
import {useChatDraft} from '../../hooks/useChatDraft'
import {useJob,jobFinished,type JobState} from '../../hooks/useJob'
import {t,useLocale} from '../../i18n'
import {translateError} from '../../i18n/errors'
import {LearningResult,LearningJob,ModelOverride,PendingImage,OptimisticOwner,ATTACH_ALLOWED,ATTACH_LIMIT} from './contracts'
import type {useChatPageController} from './useChatPageController'

export function ChatPageView({controller}:{controller:ReturnType<typeof useChatPageController>}){
 const {sessionId,initialAgent,initialProvider,initialModel,onSession,openModels,openSettings,openExtensions,switchMode,settingsTarget,active,onOpenNavigation,newConversationRevision,loc,legacyMcpRuntime,sessions,agents,providers,current,selectedSession,transcript,messages,approvals,input,setInput,adoptNewSession,pickerRevision,setPickerRevision,chooseAI,agentChoice,setAgentChoice,chatModeOverride,setChatModeOverride,override,setOverride,defaultAgent,agentMode,agentId,activeAgent,manual,restoringRoute,route,providerId,model,selectedProvider,enabledProviders,catalogue,models,modelError,selectedModel,canDisableThinking,setRoute,turnSession,setTurnSession,savedMessageId,setSavedMessageId,optimisticOwner,setOptimisticOwner,approvalBusy,setApprovalBusy,liveApproval,setLiveApproval,learningJob,setLearningJob,job,approval,dismissedError,setDismissedError,error,setError,busy,setBusy,live,setLive,thought,setThought,thinking,setThinking,toolStatus,setToolStatus,reasoningKo,setReasoningKo,showReasoning,setShowReasoning,toolsEnabled,setToolsEnabled,thinkingEnabled,setThinkingEnabled,autoLearn,setAutoLearn,reasoningEffort,setReasoningEffort,effectiveReasoningEffort,effectiveThinkingEnabled,learning,setLearning,slashOpen,setSlashOpen,slashActive,setSlashActive,commandInfo,setCommandInfo,mcpQuickOpen,setMcpQuickOpen,mcpInstalled,setMcpInstalled,mcpResults,setMcpResults,mcpQuickBusy,setMcpQuickBusy,mcpNotice,setMcpNotice,mcpLastQuery,setMcpLastQuery,inputRef,imageInputRef,pendingImages,setPendingImages,uploading,setUploading,pendingImagesRef,onPickImages,discardPendingImages,removeImage,stream,pendingTurn,streamBuffer,clearStreamBuffer,flushStreamBuffer,queueStreamDelta,activeTurnSession,stoppingRef,stopping,setStopping,attachmentScope,view,viewingTurn,lastSeenOwnerIndex,ownerReceived,showOptimisticOwner,slashItems,transcriptRevision,alertMessage,visibleAlert,moreBelow,setMoreBelow,scrollRef,onScroll,jumpDown,reportLearning,learnSession,chooseAgent,pickSession,resetLocal,stopChat,loadQuickMcp,verifyQuickMcp,registerQuickMcp,toggleQuickMcp,removeQuickMcp,executeMcpCommand,executeCommand,chooseSlash,send,approve,appendKey,emptyConversation,lastNewConversation}=controller
 return <div className="conversation-page flex h-full min-h-0">
  <div className="conversation-view relative flex h-full min-h-0 min-w-0 flex-1 flex-col">

   <div ref={scrollRef} onScroll={onScroll} data-chat-scroll aria-label={t('ui.label.conversations')} className="min-h-0 flex-1 overflow-y-auto overscroll-contain">{current&&transcript.loading?<div className="flex h-full min-h-52 items-center justify-center gap-3 text-sm text-muted" role="status"><LoaderCircle size={20} className="animate-spin"/>{t('history.loading')}</div>:!messages.length&&!showOptimisticOwner&&!(busy&&viewingTurn)?<ChatWelcome loading={sessions.loading||providers.loading||catalogue.loading} error={providers.error} onRetry={()=>{void providers.reload();void sessions.reload()}}
    />
   :<div className={'chat-transcript mx-auto flex min-h-full w-full max-w-conversation flex-col gap-7 px-4 py-7 sm:px-7 '+(busy&&viewingTurn?'chat-transcript--responding':'')}>{messages.filter(m=>m.role!=='tool').map(m=><ChatMessageView key={m.id} active={active} message={m} agentName={agents.value.find(a=>a.id===m.agent_id)?.name} showReasoning={showReasoning} />)}{showOptimisticOwner&&<ChatMessageView key="optimistic-owner" message={{id:'optimistic-owner',session_id:current||'',role:'user',content:optimisticOwner!.content,created_at:''}}/>}{viewingTurn&&(live||thought||busy)&&<div className="chat-message chat-message--assistant flex min-w-0 items-start gap-3 justify-start assistant" data-message data-message-role="assistant"><div className="grid size-9 shrink-0 place-items-center rounded-xl bg-canvas text-ink ai"><Sparkles size={17}/></div><div className="chat-message-body relative min-w-0 flex-1"><div className="mb-2 flex items-center gap-2 text-xs font-bold text-ink">DOMINION <span>{busy?t('ui.label.live'):savedMessageId?'대화 내역 동기화 중':'중단된 응답 · 미저장'}</span>{busy&&thought&&!showReasoning&&<span className="inline-flex items-center gap-1 rounded bg-canvas px-1.5 py-0.5 text-[10px] font-medium text-muted"><BrainCircuit size={11}/> {t('chat.thinkingNow')}</span>}</div>{showReasoning&&thought&&<details className="mb-3 max-h-56 overflow-y-auto rounded-xl border border-divider bg-canvas p-3 text-[11px] leading-5 text-muted" open={thinking}><summary className="cursor-pointer select-none" onClick={e=>{e.preventDefault();setThinking(x=>!x)}}><BrainCircuit size={14} className="inline"/> {t('chat.reasoningProcess',{count:thought.length.toLocaleString()} )} <ChevronRight size={13} className="inline"/></summary><div className="mt-2 whitespace-pre-wrap">{thought}</div></details>}{live&&<div className="chat-message-content min-w-0 break-words text-base leading-7 text-ink [&_p]:my-2 [&_pre]:overflow-x-auto [&_pre]:rounded-xl [&_pre]:bg-ink [&_pre]:p-4 [&_pre]:text-surface [&_code]:break-words [&_ul]:list-disc [&_ul]:pl-6"><ChatRichText text={live}/></div>}{!busy&&!savedMessageId&&live&&<Button type="button" variant="ghost" aria-label="중단된 답변 복사" onClick={()=>void navigator.clipboard.writeText(live)} className="mt-2 inline-flex items-center gap-1.5 rounded-lg px-2 py-1 text-[11px] text-muted hover:bg-canvas"><Copy size={14}/>내용 복사</Button>}{busy&&!live&&<div className="flex items-center gap-2 text-xs text-muted"><i/><i/><i/></div>}</div></div>}{viewingTurn&&toolStatus&&<div className="inline-flex items-center gap-2 rounded-lg bg-canvas px-3 py-1.5 text-xs text-muted"><TerminalSquare size={15}/>{toolStatus}</div>}</div>}</div>
   {moreBelow&&<Button type="button" variant="ghost" onClick={jumpDown} aria-label="최신 메시지로 이동" className="chat-scroll-to-bottom absolute bottom-[132px] left-1/2 z-20 -translate-x-1/2 inline-flex items-center gap-2 rounded-full border border-divider bg-surface px-3 py-2 text-[12px] font-semibold text-muted shadow-md hover:bg-canvas"><ArrowDown size={16}/>최신 메시지</Button>}
   <div className="conversation-composer-wrap z-10 mt-auto w-full shrink-0 bg-surface px-3 pb-3 pt-2 sm:px-6 sm:pb-6"><div className="mx-auto w-full max-w-conversation">{approval&&<div className="mb-3 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-warning/20 bg-warning-soft p-3 text-xs text-warning"><div><ShieldAlert size={20}/><span><strong>{t('chat.approval')}</strong><small>{approval.tool} · {JSON.stringify(approval.args??{}).slice(0,150)}</small></span></div><div><Action variant="secondary" disabled={approvalBusy} onClick={()=>approve(false)}>{t('chat.deny')}</Action><Action disabled={approvalBusy} onClick={()=>approve(true)}><Check size={15}/> {t('chat.approve')}</Action></div></div>}
    {visibleAlert&&<div role="alert" className="mb-3 rounded-xl border border-danger/20 bg-danger-soft p-3 text-xs text-danger"><CircleHelp size={16}/>{visibleAlert}<Button type="button" aria-label="오류 닫기" onClick={()=>setDismissedError({session:current,message:visibleAlert})}><X size={14}/></Button></div>}
    {modelError&&!model&&<div className="mb-3 text-xs text-muted">{t('welcome.modelError')} <Button onClick={chooseAI}>{t('chat.modelPick')} <ArrowRight size={13}/></Button></div>}
    {commandInfo&&<div role="status" className="mb-3 max-h-36 overflow-auto whitespace-pre-wrap rounded-xl border border-divider bg-brand-soft p-3 text-xs leading-6 text-ink">{commandInfo}</div>}
    {mcpQuickOpen&&<McpQuickConnect installed={mcpInstalled} results={mcpResults} busy={mcpQuickBusy}
     notice={mcpNotice} lastQuery={mcpLastQuery} onClose={()=>setMcpQuickOpen(false)}
     onSearch={query=>void executeMcpCommand('search '+query)}
     onAdd={entry=>void registerQuickMcp(entry)}
     onToggle={(entry,enabled)=>void toggleQuickMcp(entry,enabled)}
     onRemove={entry=>void removeQuickMcp(entry)}
     onManage={openExtensions}/>}
    {toolsEnabled&&selectedProvider&&(((selectedProvider.local||selectedProvider.kind==='ollama')&&selectedProvider.toolMode==='compat')||selectedProvider.capabilities?.toolCalling===false||selectedProvider.modelCapabilities?.[model]?.toolCalling===false)&&<div role="status" className="mb-2 flex flex-wrap items-center gap-2 rounded-lg border border-divider bg-canvas px-3 py-2 text-xs text-muted">
      <Wrench size={15} className="shrink-0"/>
      <span className="min-w-0 flex-1">{selectedProvider.capabilities?.toolCalling===false||selectedProvider.modelCapabilities?.[model]?.toolCalling===false
       ?(loc==='en'?'This connection declares tool calling unavailable.':'연결 설정에서 이 모델의 도구 호출이 미지원으로 지정돼 있습니다.')
       :(loc==='en'?'Legacy text-based tools are active. Native tool calling can be configured in AI connections.':'이 연결은 구형 텍스트 도구 방식입니다. 정식 Tool Calling은 AI 연결에서 설정할 수 있습니다.')}</span>
      <Button type="button" variant="ghost" size="sm" className="!min-h-10 !shrink-0 !text-xs" onClick={openModels}>{loc==='en'?'Connections':'연결 설정'}</Button>
    </div>}
    <div className="relative">
    {pendingImages.length>0&&<div className="mb-2 flex flex-wrap items-center gap-2">
     {pendingImages.map(item=><div key={item.key} className="relative h-16 w-16 overflow-hidden rounded-lg border border-divider bg-canvas">
      <img src={item.preview} alt={item.file.name} className="h-full w-full object-cover"/>
      <button type="button" onClick={()=>removeImage(item.key)} aria-label={t('chat.attachRemove')} title={t('chat.attachRemove')} className="absolute -right-1 -top-1 grid size-8 place-items-center rounded-full bg-black/70 text-white shadow-sm hover:bg-black/85 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand"><X size={12}/></button>
     </div>)}
    </div>}
    {slashOpen&&<SlashMenu items={slashItems} active={slashActive} onChoose={chooseSlash}/>}
    <ConversationComposer value={input} onChange={next=>{setInput(next);setSlashOpen(next.startsWith('/')&&!next.includes('\n')&&(!/\s/.test(next)||/^\/(?:model|agent|mcp)\s+\S*$/.test(next)));setSlashActive(0)}}
     onSend={send} inputRef={inputRef} label={t('chat.messageAria')} placeholder={t('chat.inputPlaceholder')} onKeyDown={appendKey} slashOpen={slashOpen}
     options={<>
       <Button variant="ghost" size="icon" className="!h-11 !w-11 md:hidden" onClick={onOpenNavigation} aria-label={t('chat.listExpand')} title={t('chat.recent')}><Menu size={17}/></Button>
       <ConversationTargetPicker openRevision={pickerRevision} active={active} providers={enabledProviders} agents={agents.value} providerId={providerId} model={model} agentId={agentMode?agentId:''} catalogue={catalogue}
        onModel={(provider,chosenModel)=>{setChatModeOverride({scope:current,mode:agentMode||Boolean(selectedSession?.agentId)?'agent':'chat'});if(!agentMode&&!selectedSession?.agentId)setAgentChoice(undefined);setRoute(provider,chosenModel)}} onAgent={chooseAgent}/>
       <Button type="button" variant="ghost" size="sm" aria-pressed={toolsEnabled}
        aria-label={loc==='en'?'Use built-in tools':'기본 도구 사용'}
        title={toolsEnabled?(loc==='en'?'Built-in search, files and code tools are ready. External tools are managed in Extensions.':'검색·파일·코드 등 내장 도구를 사용할 수 있습니다. 외부 도구는 확장 프로그램에서 관리합니다.'):(loc==='en'?'Enable built-in tools':'검색·파일·코드 도구 켜기')}
        onClick={()=>setToolsEnabled(!toolsEnabled)} disabled={busy}
        className={'!min-h-8 !gap-1.5 !rounded-lg !px-2 !text-xs '+(toolsEnabled?'!bg-canvas !font-medium !text-ink':'!text-muted')}>
        <Wrench size={15}/><span>{loc==='en'?(toolsEnabled?'Tools on':'Tools off'):(toolsEnabled?'도구 켜짐':'도구 꺼짐')}</span>
       </Button>

       <Button type="button" variant="ghost" size="icon" className="!h-11 !w-11 !border-0 !bg-transparent !text-muted" title={t('chat.attach')} aria-label={t('chat.attach')} onClick={()=>imageInputRef.current?.click()} disabled={busy||uploading||Boolean(selectedSession?.roomId)}>{uploading?<LoaderCircle size={16} className="animate-spin"/>:<Paperclip size={16}/>}</Button>
       <input ref={imageInputRef} type="file" accept={ATTACH_ALLOWED.join(',')} multiple className="sr-only" aria-label={t('chat.attach')} onChange={onPickImages}/>



</>} actions={<>
       {busy?<ComposerSendButton variant="danger" type="button" onClick={()=>void stopChat()} disabled={stopping} title={stopping?t('chat.stopping'):t('chat.stop')} aria-label={stopping?t('chat.stopping'):t('chat.stop')}>{stopping?<LoaderCircle size={18} className="animate-spin"/>:<Square size={18} fill="currentColor"/>}</ComposerSendButton>
       :<ComposerSendButton disabled={stopping||uploading||Boolean(selectedSession?.roomId)||(Boolean(current)&&sessions.loading)||(!input.trim()&&!pendingImages.length)} type="submit" title={t('chat.send')}><ArrowUp size={19}/></ComposerSendButton>}</>}/>
</div>
   </div></div>
  </div>
  {settingsTarget&&createPortal(<ConversationSettings permissionControl={agentMode||toolsEnabled?<ExecutionPermissionsSetting/>:undefined} reasoningControl={<ReasoningSelect value={effectiveReasoningEffort} onChange={effort=>{setReasoningEffort(effort);setThinkingEnabled(effort!=='none')}} model={selectedModel} requireCatalog={selectedProvider?.kind==='codex'} className="w-full"/>} showReasoning={showReasoning} setShowReasoning={setShowReasoning} reasoningKo={reasoningKo} setReasoningKo={setReasoningKo} thinkingEnabled={effectiveThinkingEnabled} setThinkingEnabled={setThinkingEnabled} canDisableThinking={canDisableThinking} reasoningEffort={effectiveReasoningEffort} setReasoningEffort={setReasoningEffort} toolsEnabled={toolsEnabled} setToolsEnabled={setToolsEnabled} autoLearn={agentMode&&autoLearn} autoLearnUnavailable={!agentMode} setAutoLearn={setAutoLearn} optionsBusy={busy} onManageExtensions={openExtensions} learning={learning} learnDisabled={!agentMode||!current||Boolean(selectedSession?.roomId)||busy} onLearn={learnSession}/>,settingsTarget)}
 </div>
}
