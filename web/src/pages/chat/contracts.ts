import type {JobState} from '../../hooks/useJob'

export type LearningResult={memories:number;skill:boolean}
export type LearningJob=JobState & {result?:LearningResult}
export type ModelOverride={scope?:string;providerId:string;model:string}
export type PendingImage={key:string;file:File;preview:string}
export type OptimisticOwner={sessionId:string|undefined;content:string;lastSeenMessageId:string|undefined;persistedId?:string}
export const ATTACH_ALLOWED=['image/png','image/jpeg','image/webp','image/gif']
export const ATTACH_LIMIT=8
