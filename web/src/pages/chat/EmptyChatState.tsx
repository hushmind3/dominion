import {ArrowRight,UsersRound} from 'lucide-react'
import {Button} from '../../components/Primitives'
import {t} from '../../i18n'

// Consumer first screen: one line, three suggestions, one group entry.
// Nothing else competes with the composer below.
export function EmptyChatState({model,onExample,onOpenModels,onOpenRooms}:{model:string;onExample:(example:string)=>void;onOpenModels:()=>void;onOpenRooms:()=>void}){
 return <>
    <h1 className="mb-8 text-center !text-ui-2xl font-bold tracking-[-.03em] text-ink">{t('chat.newChatHeading')}</h1>
    <div className="flex flex-wrap justify-center gap-2">{(model?[t('chat.example1'),t('chat.example2'),t('chat.example3')]:[t('chat.exampleRecommend'),t('chat.example2'),t('chat.example3')]).map(example=><Button type="button" key={example} onClick={()=>onExample(example)} variant="secondary" className="!rounded-full !px-4 !py-2 !text-ui-sm !font-normal">{example}</Button>)}</div>
    <Button type="button" onClick={onOpenRooms} title={t('chat.groupDesc')} variant="ghost" className="mx-auto mt-6 inline-flex items-center gap-2 !text-ui-sm font-semibold text-ink">
     <UsersRound size={16}/> {t('chat.groupTitle')} <ArrowRight size={14} className="text-muted"/>
    </Button>
    {!model&&<Button type="button" onClick={onOpenModels} variant="ghost" className="mx-auto mt-2 inline-flex items-center gap-2 !text-ui-sm text-muted">
     {t('chat.connectFirst')} <ArrowRight size={14}/>
    </Button>}
 </>
}
