import {createPortal} from 'react-dom'
import type {ReactNode} from 'react'
import {Eye,SlidersHorizontal,X} from 'lucide-react'
import {Button,TextInput} from './Primitives'
import {useAnchoredPanel} from '../hooks/useAnchoredPanel'
import {t,useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'

type Props={
 open:boolean;onOpenChange:(open:boolean)=>void
 showReasoning:boolean;setShowReasoning:(value:boolean)=>void
 /** Consumer diet: response/tool defaults are fixed or live in
  * extraControls/inspector. These legacy props are accepted for caller
  * compatibility and intentionally not rendered as toggles. */
 reasoningKo?:boolean;setReasoningKo?:(value:boolean)=>void
 thinkingEnabled?:boolean;setThinkingEnabled?:(value:boolean)=>void;canDisableThinking?:boolean
 reasoningEffort?:string;setReasoningEffort?:(value:string)=>void
 toolsEnabled?:boolean;setToolsEnabled?:(value:boolean)=>void
 autoLearn?:boolean;setAutoLearn?:(value:boolean)=>void
 learning?:boolean;learnDisabled?:boolean;onLearn?:()=>void|Promise<void>
 optionsBusy?:boolean;notice?:string;optionsHint?:string;extraControls?:ReactNode
}
/** Shared chat controls: readable labels, native checkboxes and unchanged
 * persistence callbacks for both single chat and nine-agent rooms. */
export function ConversationSettings({open,onOpenChange,showReasoning,setShowReasoning,notice,optionsHint,extraControls}:Props){
 useLocale()
 const settingsPanel=useAnchoredPanel(open,()=>onOpenChange(false),340,'top')
 const row='flex min-h-12 cursor-pointer items-center justify-between gap-4 rounded-xl px-3 py-3 text-ink-soft transition-colors hover:bg-surface-soft focus-within:bg-surface-soft'
 const check='size-5 shrink-0 cursor-pointer accent-brand-warm focus-visible:outline-2 focus-visible:outline-offset-2 disabled:cursor-not-allowed'
 return <div className="relative">
  <Button type="button" variant="ghost" ref={settingsPanel.trigger} onClick={()=>onOpenChange(!open)}
   className="inline-flex !min-h-9 items-center gap-1.5 !rounded-lg !border-0 !px-2.5 !text-ui-xs !font-semibold text-muted-strong hover:bg-surface-warm"
   title={t('chat.settings')} aria-label={t('chat.settings')} aria-expanded={open} aria-haspopup="dialog">
   <SlidersHorizontal size={16}/>
  </Button>
  {open&&settingsPanel.position&&createPortal(
   <div ref={settingsPanel.panel} style={settingsPanel.position} role="dialog" aria-label={t('chat.settings')}
    className="z-[80] max-w-full overflow-y-auto overscroll-contain rounded-2xl border border-divider bg-surface p-3 shadow-xl">
    <div className="flex items-start justify-between gap-2 border-b border-divider px-2 pb-3">
     <div><h3 className="text-ui-body font-bold text-ink-soft">{t('chat.settings')}</h3>
      <p className="mt-1 text-ui-xs leading-5 text-muted">
       {tx('convset.adjust.how.replies.are.generated.d13bfe')}
      </p>
     </div>
     <Button type="button" variant="ghost" size="icon" className="!size-9" aria-label={tx('convset.close.settings.b551cb')}
      onClick={()=>onOpenChange(false)}><X size={17}/></Button>
    </div>
    <p className="px-3 pb-1 pt-3 text-ui-tiny font-bold tracking-[.08em] text-muted">
     {tx('convset.display.44746e')}
    </p>
    <label className={row}>
     <span className="flex min-w-0 items-start gap-2.5"><Eye size={18} className="mt-0.5 shrink-0 text-muted"/>
      <span><strong className="block text-ui-sm font-semibold">{t('chat.showReasoning')}</strong>
       <small className="mt-1 block text-ui-xs leading-5 text-muted">
        {tx('convset.show.model.reasoning.when.provided.97e03c')}
       </small>
      </span>
     </span>
     <TextInput type="checkbox" className={check} checked={showReasoning} onChange={e=>setShowReasoning(e.target.checked)}/>
    </label>
    <div className="mt-2 border-t border-divider pt-1">
     <p className="px-3 pb-1 pt-3 text-ui-tiny font-bold tracking-[.08em] text-muted">{tx('convset.response.tools.935c6d')}</p>
     {optionsHint&&<p className="px-3 pb-1 text-ui-xs leading-5 text-muted">{optionsHint}</p>}
     {extraControls&&<div className="grid gap-2 px-3 pb-2">{extraControls}</div>}
    </div>
    {notice&&<p role="status" className="px-2 py-2 text-ui-xs leading-5 text-ink-muted">{notice}</p>}
   </div>,document.body)}
 </div>
}
