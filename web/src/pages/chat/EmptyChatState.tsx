import {ArrowRight,Compass} from 'lucide-react'
import {Button} from '../../components/Primitives'
import {t} from '../../i18n'

export function EmptyChatState({model,onExample,onOpenModels}:{model:string;onExample:(example:string)=>void;onOpenModels:()=>void}){
 return <>
    <div className="mb-8 text-center"><div><h1 className="!text-ui-2xl font-bold tracking-[-.03em] text-ink">{t('chat.newChatHeading')}</h1><p className="mt-1 text-ui-sm text-muted">{t('chat.newChatDesc')}</p></div></div>
    <div className="grid gap-3">{[t('chat.example1'),t('chat.example2'),t('chat.example3')].map(example=><Button type="button" key={example} onClick={()=>onExample(example)} variant="secondary" className="!justify-between !px-4 !py-3 !text-left !text-ui-sm !font-normal">{example}<ArrowRight size={14} className="shrink-0 text-muted"/></Button>)}</div>
    {!model&&<Button type="button" onClick={onOpenModels} className="mt-4 inline-flex items-center gap-2 self-start text-ui-xs font-semibold text-brand"><Compass size={15}/> {t('chat.connectFirst')} <ArrowRight size={14}/></Button>}
 </>
}
