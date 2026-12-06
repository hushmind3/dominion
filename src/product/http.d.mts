import type {IncomingMessage,ServerResponse} from 'node:http'
export function productMiddleware(agentDir:string|undefined):(req:IncomingMessage,res:ServerResponse,next:()=>void)=>void
