/** A completed native run is not automatically a verified task. */
import {uiExtraKo,type UiExtraKey} from './i18n/uiExtraKo.ts'
import {uiExtraEn} from './i18n/uiExtraEn.ts'
const label=(key:UiExtraKey,lang:'ko'|'en')=>lang==='en'?uiExtraEn[key]:uiExtraKo[key]
export type ExecutionOutcome={status:string;taskOutcome?:string|null;verified?:boolean|null;acceptancePassed?:boolean|null}
export function completionEvidence(run:ExecutionOutcome,lang:'ko'|'en'):{label:string;kind:'verified'|'answer'|'unverified'}|null{
 if(run.status!=='completed')return null
 // Mirror the public SDK's proof contract: success requires both fields.
 // Verification alone can record a failed or inconclusive acceptance check.
 if(run.taskOutcome==='succeeded'&&run.verified===true&&run.acceptancePassed!==false)
  return {label:label('execstatus.verified.893da2',lang),kind:'verified'}
 if(run.taskOutcome==='answered_unverified')
  return {label:label('execstatus.answer.saved.c91315',lang),kind:'answer'}
 return {label:label('execstatus.completed.298960',lang),kind:'unverified'}
}
