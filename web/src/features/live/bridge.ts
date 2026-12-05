// DOMINION presentation adapter. Media/controller/transport logic is upstream.
import {piInvoke,onNative} from '../../pi-desktop'
export const IPC={invoke:{"liveVoiceStatus":"pi-desktop/voice/live/status","liveVoicePrepare":"pi-desktop/voice/live/prepare","liveVoiceConnect":"pi-desktop/voice/live/connect","liveVoiceSetMuted":"pi-desktop/voice/live/setMuted","liveVoiceReportMedia":"pi-desktop/voice/live/reportMedia","liveVoiceReportPlayback":"pi-desktop/voice/live/reportPlayback","liveVoiceReportDelegation":"pi-desktop/voice/live/reportDelegation","liveVoiceReportControlApplied":"pi-desktop/voice/live/reportControlApplied","liveVoiceEnd":"pi-desktop/voice/live/end","liveVoiceHeartbeat":"pi-desktop/voice/live/heartbeat","liveVoiceResolveWorkSelection":"pi-desktop/voice/live/work/resolveSelection","liveVoiceStopWorkOperation":"pi-desktop/voice/live/work/stopOperation","liveVoiceCancelQueuedOperation":"pi-desktop/voice/live/work/cancelQueuedOperation","liveVoiceWidgetAction":"pi-desktop/voice/live/widget/action","liveVoiceWidgetOwnerState":"pi-desktop/voice/live/widget/ownerState","liveVoiceWidgetVisibility":"pi-desktop/voice/live/widget/visibility"},event:{"liveVoiceChanged":"pi-desktop/voice/live/event/changed","liveVoicePort":"pi-desktop/voice/live/event/port","liveVoiceControl":"pi-desktop/voice/live/event/control","liveVoiceTranscript":"pi-desktop/voice/live/event/transcript","liveVoiceWidgetState":"pi-desktop/voice/live/event/widgetState","liveVoiceWidgetAction":"pi-desktop/voice/live/event/widgetAction"}}
declare global {
 interface Window {
  piDesktop?:{
   invoke:<T=unknown>(channel:string,...args:unknown[])=>Promise<{ok:true;data:T}|{ok:false;error:{code:string;message:string;retriable?:boolean}}>;
   on:(channel:string,listener:(payload:unknown)=>void)=>()=>void;
   onLiveVoicePort?:()=>()=>void;
   channels:{invoke:Record<string,string>;event:Record<string,string>};
   getDroppedFilePath?:(file:File)=>string|null;
  }
 }
}
export const api={getSettings:()=>piInvoke('settingsGet'),onSettingsChanged:(fn:(patch:any)=>void)=>onNative('settingsChanged',fn)}
let activeSessionId:string|undefined
let navigate:((id:string)=>void)|undefined
export function bindVoiceNavigation(id:string|undefined,open:(id:string)=>void){activeSessionId=id;navigate=open;return()=>{if(navigate===open){activeSessionId=undefined;navigate=undefined}}}
export const useAppStore={getState:()=>({activeSessionId,selectSession:async(id:string)=>{
 const result=await piInvoke('sessionGet',{id,messageLimit:1,contentLimit:1})
 if(!result.session||!navigate)throw Error('세션을 열 수 없습니다.')
 navigate(id)
}})}
