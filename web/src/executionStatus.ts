/** A completed native run is not automatically a verified task. */
export type ExecutionOutcome={status:string;taskOutcome?:string|null;verified?:boolean|null;acceptancePassed?:boolean|null}
export function completionEvidence(run:ExecutionOutcome,lang:'ko'|'en'):{label:string;kind:'verified'|'answer'|'unverified'}|null{
 if(run.status!=='completed')return null
 const en=lang==='en'
 // Mirror the public SDK's proof contract: success requires both fields.
 // Verification alone can record a failed or inconclusive acceptance check.
 if(run.taskOutcome==='succeeded'&&run.verified===true&&run.acceptancePassed!==false)
  return {label:en?'Verified result':'검증된 완료',kind:'verified'}
 if(run.taskOutcome==='answered_unverified')
  return {label:en?'Answer saved · unverified':'응답 저장 · 미검증',kind:'answer'}
 return {label:en?'Completed · unverified':'실행 종료 · 미검증',kind:'unverified'}
}
