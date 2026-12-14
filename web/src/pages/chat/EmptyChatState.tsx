import {ArrowRight,Compass,UsersRound} from 'lucide-react'
import {Button} from '../../components/Primitives'
import {t} from '../../i18n'

// First screen is one consumer chat. The group experience is introduced
// here conversationally, not buried in settings: one card explains what
// a group feels like and jumps straight to the group tab.
export function EmptyChatState({model,onExample,onOpenModels,onOpenRooms}:{model:string;onExample:(example:string)=>void;onOpenModels:()=>void;onOpenRooms:()=>void}){
 return <>
    <div className="mb-8 text-center"><div><h1 className="!text-ui-2xl font-bold tracking-[-.03em] text-ink">{t('chat.newChatHeading')}</h1><p className="mt-1 text-ui-sm text-muted">{t('chat.newChatDesc')}</p></div></div>
    <div className="grid gap-3">{[t('chat.example1'),t('chat.example2'),t('chat.example3')].map(example=><Button type="button" key={example} onClick={()=>onExample(example)} variant="secondary" className="!justify-between !px-4 !py-3 !text-left !text-ui-sm !font-normal">{example}<ArrowRight size={14} className="shrink-0 text-muted"/></Button>)}</div>
    <Button type="button" onClick={onOpenRooms} variant="secondary" className="mt-3 !items-start !justify-between !px-4 !py-3 !text-left">
     <span className="flex min-w-0 items-start gap-3">
      <UsersRound size={18} className="mt-0.5 shrink-0 text-brand"/>
      <span className="min-w-0">
       <strong className="block text-ui-sm font-semibold text-ink">{t('chat.groupTitle')}</strong>
       <span className="mt-0.5 block text-ui-xs font-normal leading-5 text-muted">{t('chat.groupDesc')}</span>
       <span className="mt-1 block text-ui-xs font-semibold text-brand">{t('chat.groupOpen')}</span>
      </span>
     </span>
     <ArrowRight size={14} className="mt-1 shrink-0 text-muted"/>
    </Button>
    {!model&&<Button type="button" onClick={onOpenModels} className="mt-4 inline-flex items-center gap-2 self-start text-ui-xs font-semibold text-brand"><Compass size={15}/> {t('chat.connectFirst')} <ArrowRight size={14}/></Button>}
 </>
}
