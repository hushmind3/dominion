import { obj, str } from "@earendil-works/pi-schema";
import {
  AssistantEntry, configure, defineExtension, defineTool
} from "@earendil-works/pi-durable";

// Native Pi child conversation ownership: the parent ToolTask owns every
// delegated task. Pi checkpoints the child creation and same requestId, so
// recovery reattaches rather than launching another billable submission.
export function makeSubagentExtension() {
  const subagent=defineExtension({
    name:"dominion-subagents",
    tools:[
      defineTool({
        name:"delegate_task",
        description:"Delegate one well-scoped research or coding step to a separate Pi agent and return its actual answer. Use this to split substantial work, not to replace ordinary tool calls.",
        parameters:obj({task:str({description:"Self-contained task and output requirements"})}),
        replay:"safe",
        async execute(args,api,context){
          if(args.task.length>12000)throw new Error("Delegated task exceeds 12000 characters");
          const child=await api.commit(async tx=>{
            const previous=(await tx.scanConversations({ownerTaskId:api.taskId},1)).items[0];
            if(previous)return previous.id;
            const created=await tx.createConversation({ownership:{kind:"task",taskId:api.taskId}});
            // A subagent may use Pi tools and original model, but must not
            // recursively create unlimited further subagents.
            await configure(tx,created.id,{extensions:{remove:[subagent]},maxTurns:16});
            return created.id;
          },context);
          await api.details({conversationId:child},context);
          const handle=await api.conversation(child,context);
          if(!handle)throw new Error("Pi subagent conversation is missing");
          const submitted=await handle.submit({
            type:"input",content:args.task,requestId:"subagent:"+api.taskId
          },context);
          const settled=await submitted.wait(context);
          if(settled.status!=="done"||settled.type!=="input")
            return {output:[{type:"text",text:"Subagent not completed: "+String(settled.reason??"unknown") }],isError:true};
          // Read the child's answer through the Pi session transaction;
          // api.entry() is scoped to the parent conversation.
          const answer=await api.commit(tx=>tx.entry(AssistantEntry,settled.answer),context);
          const message=answer?.model?.map(model=>model.content?.filter(c=>c.type==="text")
            .map(c=>c.text).join("")??"").join("\n")??"";
          return {
            output:[{type:"text",text:message.slice(0,12000)||"Subagent returned no textual answer"}],
            details:{conversationId:child,submissionId:submitted.id}
          };
        }
      })
    ]
  });
  return subagent;
}
