import test from "node:test";
import assert from "node:assert/strict";
import {contentText,projectMessages,piEvent} from "../src/pi/presentation.mjs";

test("Pi messages remain distinct from tool evidence",()=>{
  const messages=[
    {role:"user",content:"hello"},
    {role:"assistant",stopReason:"toolUse",content:[
      {type:"text",text:"I will inspect"},
      {type:"toolCall",id:"call1",name:"read",arguments:{path:"README.md"}}
    ]},
    {role:"toolResult",toolName:"read",isError:true,content:[{type:"text",text:"ENOENT"}]},
    {role:"assistant",stopReason:"stop",content:[{type:"text",text:"Cannot read the file"}]},
    {role:"system",content:"system context"}
  ];
  const result=projectMessages(messages);
  assert.deepEqual(result.map(m=>m.role),["user","assistant","tool","assistant"]);
  assert.equal(result[1].calls[0].name,"read");
  assert.equal(result[2].tool,"read");
  assert.equal(result[2].error,true);
  assert.equal(result[3].stopReason,"stop");
});
test("Official Pi events are forwarded as data, not invented agent state",()=>{
  const text=piEvent({type:"message_update",assistantMessageEvent:{type:"text_delta",delta:"한글"}},"general");
  assert.equal(text.delta,"한글");
  assert.equal(text.session,"general");
  const tool=piEvent({type:"tool_execution_end",toolName:"bash",toolCallId:"t1",isError:true},"general");
  assert.equal(tool.tool,"bash");
  assert.equal(tool.isError,true);
  assert.equal(contentText([{type:"text",text:"A"},{type:"image",data:"x"},{type:"text",text:"B"}]),"AB");
});
