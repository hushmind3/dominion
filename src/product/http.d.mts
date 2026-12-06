import type {IncomingMessage,ServerResponse} from 'node:http'
type ProductHandler=((req:IncomingMessage,res:ServerResponse,next:()=>void)=>void)&{start:()=>void;close:()=>Promise<void>}
export function productMiddleware(agentDir:string|undefined):ProductHandler
