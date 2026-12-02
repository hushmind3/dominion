import test from "node:test";
import assert from "node:assert/strict";
import { once } from "node:events";
import { makeHttpServer } from "../src/http.mjs";

test("Fresh Pi server exposes local app and relays one real engine request",async()=>{
  const calls=[];
  let stopped=0;
  const engine={
    model:()=>({provider:"ollama",model:"qwen3:8b",mode:"read-only"}),
    list:async()=>["general"],
    transcript:async id=>({session:id,items:[],hasEarlier:false}),
    usage:async()=>({models:{}}),
    memories:async()=>[{id:"mem1",text:"Pi Durable"}],
    abort:async id=>({status:"aborted",session:id}),
    send:async(...args)=>{
      calls.push(args);
      return args[3]?.length?{status:"verification_failed",answer:"Pi said done",
        verified:false,checkResults:[{kind:"fileExists",path:"missing.txt",ok:false}]}:
        {status:"completed",answer:"Pi response",verified:null,checkResults:[]};
    },
    approvals:()=>[{id:"00000000-0000-4000-8000-000000000001",
      tool:"bash",session:"general",argumentsText:'{"command":"echo hi"}'}],
    decideApproval:(id,allow)=>id==="00000000-0000-4000-8000-000000000001"&&allow===true,
    watch:async(_id,onChange)=>{onChange({entries:[]});return ()=>{stopped++;};}
  };
  const server=makeHttpServer(engine);server.listen(0,"127.0.0.1");await once(server,"listening");
  const address="http://127.0.0.1:"+server.address().port;
  try{
    const health=await (await fetch(address+"/api/health")).json();
    assert.equal(health.runtime,"pi-durable-1.7.0");
    const memories=await(await fetch(address+"/api/sessions/general/memories")).json();
    assert.equal(memories.items[0].id,"mem1");
    const aborted=await fetch(address+"/api/sessions/general/abort",{method:"POST"});
    assert.equal((await aborted.json()).status,"aborted");
    const html=await(await fetch(address+"/")).text();
    assert.match(html,/DOMINION/);
    const response=await fetch(address+"/api/sessions/general/messages",{
      method:"POST",headers:{"content-type":"application/json"},
      body:JSON.stringify({text:"안녕하세요",requestId:"request_1"})
    });
    assert.equal(response.status,200);
    assert.equal((await response.json()).answer,"Pi response");
    assert.deepEqual(calls,[["general","안녕하세요","request_1",undefined]]);
    const pending=await (await fetch(address+"/api/approvals")).json();
    assert.equal(pending.pending[0].tool,"bash");
    const granted=await fetch(address+"/api/approvals/00000000-0000-4000-8000-000000000001",{
      method:"POST",headers:{"content-type":"application/json"},
      body:JSON.stringify({allow:true})
    });
    assert.equal(granted.status,200);
    const invalidApproval=await fetch(address+"/api/approvals/00000000-0000-4000-8000-000000000001",{
      method:"POST",headers:{"content-type":"application/json"},
      body:JSON.stringify({allow:"yes"})
    });
    assert.equal(invalidApproval.status,400);
    const checked=await fetch(address+"/api/sessions/general/messages",{
      method:"POST",headers:{"content-type":"application/json"},
      body:JSON.stringify({text:"write file",requestId:"request_2",
        checks:[{kind:"fileExists",path:"missing.txt"}]})
    });
    assert.equal(checked.status,422,"Failed on-disk acceptance must not be reported as success");
    assert.equal((await checked.json()).verified,false);
    const blocked=await fetch(address+"/api/sessions/../messages",{
      method:"POST",headers:{"content-type":"application/json"},body:"{}"
    });
    assert.notEqual(blocked.status,200);
    const cors=await fetch(address+"/api/health",{headers:{origin:"https://evil.example"}});
    assert.equal(cors.status,403);
    const missing=await fetch(address+"/api/unknown");assert.equal(missing.status,404);
    // The Pi view must stay subscribed after an HTTP GET has been read.
    const controller=new AbortController();
    const stream=await fetch(address+"/api/sessions/general/events",
      {signal:controller.signal});
    assert.match(stream.headers.get("content-type")??"",/text\/event-stream/);
    const reader=stream.body.getReader();
    const frame=await reader.read();
    assert.match(new TextDecoder().decode(frame.value),/event: state/);
    assert.equal(stopped,0,"SSE listener must survive request completion");
    controller.abort();
    for(let n=0;n<30&&stopped===0;n++){
      await new Promise(resolve=>setTimeout(resolve,20));
    }
    assert.equal(stopped,1,"Pi view should be released when client disconnects");

  }finally{server.close();await once(server,"close");}
});
