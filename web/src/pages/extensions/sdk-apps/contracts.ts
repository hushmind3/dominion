/** Stable contract shared by every independent SDK app management surface. */
export type Manifest={schemaVersion:1;id:string;name:string;version:string;description?:string}
export type App={id:string;manifest:Manifest;enabled:boolean}
export type Grant={providerId:string;model:string;tokenBudget:number;remainingRuns:number;capability:string;generation:string;allowTaskRequests?:boolean}
export const endpoint='/api/extensions/apps'
export const empty:Manifest={schemaVersion:1,id:'',name:'',version:'1.0.0',description:''}
export const labels:Record<string,string>={queued:'대기',running:'실행 중',completed:'응답 완료',failed:'실패',cancelled:'취소',interrupted:'중단',awaiting_approval:'승인 대기',needs_review:'검토 필요',in_doubt:'실행 확인 필요'}
