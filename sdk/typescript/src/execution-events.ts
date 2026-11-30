import type {RunEvent} from './index.js';

/** The server cursor is global: gaps from other runs are valid, but an
 * unordered, foreign or nonadvancing page must never replace the cursor. */
export interface ExecutionEventPage {
 executionId:string;events:RunEvent[];nextAfter:number;hasMore:boolean;
 historyTruncated:boolean;earliestAvailableSeq?:number|null;
}
export function validExecutionEventPage(page:ExecutionEventPage,id:string,after:number,limit:number):boolean {
 if(!page||page.executionId!==id||!Array.isArray(page.events)||page.events.length>limit
   ||!Number.isSafeInteger(page.nextAfter)||page.nextAfter<after
   ||typeof page.hasMore!=='boolean'||typeof page.historyTruncated!=='boolean')return false;
 let previous=after;
 for(const event of page.events){
  if(!event||event.version!==1||event.runRef?.version!==1||event.runRef.runId!==id
    ||event.sourceJournal!=='execution'||!Number.isSafeInteger(event.eventSeq)
    ||event.eventSeq<=previous||event.eventSeq>page.nextAfter
    ||typeof event.phase!=='string'||typeof event.eventType!=='string')return false;
  previous=event.eventSeq;
 }
 return !page.hasMore||(page.events.length===limit&&previous===page.nextAfter);
}
