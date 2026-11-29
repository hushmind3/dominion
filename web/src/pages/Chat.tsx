import {useChatPageController} from './chat/useChatPageController'
import {ChatPageView} from './chat/ChatPageView'

/** Stable Chat public interface; logic and rendering evolve independently. */
export function ChatPage({sessionId,initialAgent,initialProvider,initialModel,onSession,openModels,openSettings,openExtensions,switchMode,settingsTarget,active=true,onOpenNavigation,newConversationRevision=0}:{sessionId?:string;initialAgent?:string;initialProvider?:string;initialModel?:string;onSession:(x:string|undefined)=>void;openModels:()=>void;openSettings:()=>void;openExtensions:()=>void;switchMode:(mode:'chat'|'rooms')=>void;settingsTarget?:HTMLElement|null;active?:boolean;onOpenNavigation?:()=>void;newConversationRevision?:number}){
 const controller=useChatPageController({sessionId,initialAgent,initialProvider,initialModel,onSession,openModels,openSettings,openExtensions,switchMode,settingsTarget,active,onOpenNavigation,newConversationRevision})
 return <ChatPageView controller={controller}/>
}
