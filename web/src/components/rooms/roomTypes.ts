/** Shared room composition contract for the configuration form and conversation. */
export type RoutingMode='discussion'|'round_robin'|'mentioned'
export type RoomModel={providerId:string;model:string;reasoningEffort?:string}
export type RoomDraft={
 id?:string;name:string;topic:string;ownerName:string;agentIds:string[];
 routingMode:RoutingMode;rounds:number;maxTurns:number;tokenBudget:number;
 contextBudgetTokens:number;autoModels:boolean;toolsEnabled:boolean;
 autoLearning:boolean;models:RoomModel[];reasoningEffort:string
}
