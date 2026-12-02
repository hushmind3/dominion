import test from "node:test";
import assert from "node:assert/strict";
import {createServer} from "node:http";
import {once} from "node:events";
import {mkdtemp,readFile,rm} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";

function stream(res,chunks){
  res.writeHead(200,{"content-type":"text/event-stream","cache-control":"no-cache"});
  for(const choices of chunks){
    res.write("data: "+JSON.stringify({id:"pi-test-model",object:"chat.completion.chunk",
      created:1770000000,model:"fake-local",choices})+"\n\n");
  }
  res.end("data: [DONE]\n\n");
}

test("Official Pi write tool refuses denied work and writes a real artifact only after owner approval",
  {skip:process.env.PI_INTEGRATION_TEST!=="1"},async()=>{
  const {readConfig}=await import("../src/config.mjs");
  const {createPiEngine}=await import("../src/engine.mjs");
  const root=await mkdtemp(join(tmpdir(),"dominion-pi-effects-"));
  const target=join(root,"workspace","output.txt");
  const provider=createServer(async(req,res)=>{
    if(req.url!=="/v1/chat/completions"){res.writeHead(404);res.end();return;}
    const chunks=[];
    for await(const chunk of req)chunks.push(chunk);
    const payload=JSON.parse(Buffer.concat(chunks).toString("utf8"));
    const afterTool=(payload.messages??[]).some(message=>message.role==="tool");
    if(afterTool){
      return stream(res,[[{index:0,delta:{role:"assistant",content:"I have finished."},finish_reason:"stop"}]]);
    }
    stream(res,[[
      {index:0,delta:{role:"assistant",tool_calls:[{index:0,id:"call_write",
        type:"function",function:{name:"write",
          arguments:JSON.stringify({path:"output.txt",content:"OWNER_APPROVED_ARTIFACT"})}}]},
        finish_reason:null}
    ],[
      {index:0,delta:{},finish_reason:"tool_calls"}
    ]]);
  });
  provider.listen(0,"127.0.0.1");await once(provider,"listening");
  const config=readConfig({DOMINION_DATA:join(root,"data"),
    DOMINION_WORKSPACE:join(root,"workspace"),DOMINION_PROVIDER:"ollama",
    DOMINION_MODEL:"fake-local",
    DOMINION_BASE_URL:"http://127.0.0.1:"+provider.address().port+"/v1",
    DOMINION_ENABLE_ACTIONS:"1"});
  const pi=createPiEngine(config);
  async function pendingApproval(){
    const end=Date.now()+18000;
    while(Date.now()<end){
      const item=pi.approvals()[0];
      if(item)return item;
      await new Promise(resolve=>setTimeout(resolve,20));
    }
    throw new Error("Pi did not request owner approval for its write tool");
  }
  const checks=[{kind:"fileContains",path:"output.txt",contains:"OWNER_APPROVED_ARTIFACT"}];
  try{
    const deniedTurn=pi.send("denied","Write output.txt","denied_1",checks);
    const deny=await pendingApproval();
    assert.equal(deny.tool,"write");
    assert.equal(deny.session,"denied");
    await assert.rejects(readFile(target,"utf8"),{code:"ENOENT"});
    assert.equal(pi.decideApproval(deny.id,false),true);
    const declined=await deniedTurn;
    assert.equal(declined.status,"verification_failed",JSON.stringify(declined));
    await assert.rejects(readFile(target,"utf8"),{code:"ENOENT"});

    const acceptedTurn=pi.send("approved","Write output.txt","approved_1",checks);
    const allow=await pendingApproval();
    assert.equal(allow.session,"approved");
    assert.equal(pi.decideApproval(allow.id,true),true);
    const completed=await acceptedTurn;
    assert.equal(completed.status,"completed",JSON.stringify(completed));
    assert.equal(completed.verified,true);
    assert.equal(await readFile(target,"utf8"),"OWNER_APPROVED_ARTIFACT");
    assert.deepEqual(pi.approvals(),[]);
  }finally{
    await pi.close();
    provider.close();await once(provider,"close");
    await rm(root,{recursive:true,force:true});
  }
});
