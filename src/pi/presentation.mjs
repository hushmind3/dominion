export function contentText(content){
  if(typeof content==="string")return content;
  if(!Array.isArray(content))return "";
  return content.filter(part=>part?.type==="text").map(part=>part.text??"").join("");
}
export function projectMessages(messages){
  return messages.filter(m=>["user","assistant","toolResult"].includes(m.role)).map((m,index)=>({
    id:index,
    role:m.role==="toolResult"?"tool":m.role,
    text:contentText(m.content),
    tool:m.toolName??null,error:m.isError??false,stopReason:m.stopReason??null,
    calls:m.role==="assistant"&&Array.isArray(m.content)?
      m.content.filter(part=>part?.type==="toolCall").map(part=>({
        id:part.id,name:part.name,arguments:part.arguments
      })):[]
  }));
}
export function piEvent(event,id){
  const result={type:event.type,session:id};
  if(event.type==="message_update"&&event.assistantMessageEvent?.type==="text_delta"){
    result.delta=event.assistantMessageEvent.delta;
  }
  if(event.type==="tool_execution_start"||event.type==="tool_execution_end"){
    result.tool=event.toolName;
    result.toolCallId=event.toolCallId;
    if(event.type==="tool_execution_end")result.isError=event.isError;
  }
  if(event.type==="queue_update"){
    result.steering=[...event.steering];
    result.followUp=[...event.followUp];
  }
  if(event.type==="auto_retry_start")result.reason=event.errorMessage;
  return result;
}
