import type {ChatMessage} from '../api'

export type ChatTurn={message:ChatMessage;steps:ChatMessage[]}

// Group a native execution only for display. Original messages remain intact.
// Owner turns, agent changes and legacy records without an execution ID stay separate.
export function groupChatTurns(messages:readonly ChatMessage[]):ChatTurn[]{
 const turns:ChatTurn[]=[]
 for(const message of messages){
  if(message.role==='tool')continue
  const previous=turns.at(-1)
  const execution=message.metadata?.executionId
  const same=message.role==='assistant'&&typeof execution==='string'&&Boolean(execution)&&
   previous?.message.role==='assistant'&&previous.message.metadata?.executionId===execution&&
   previous.message.agent_id===message.agent_id
  if(same){
   if(message.tool_calls?.length)previous.steps.push(message)
   else previous.message=message
  }else turns.push({message,steps:message.tool_calls?.length?[message]:[]})
 }
 return turns
}
