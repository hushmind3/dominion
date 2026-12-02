import test from "node:test";
import assert from "node:assert/strict";
import {once} from "node:events";
import {makeHttpServer} from "../src/http.mjs";
test("native Pi HTTP API forwards sessions, models, messages and stop",async()=>{
  const calls=[];
  const pi={
    list:async()=>["general"],availableModels:async()=>[{provider:"ollama",id:"test",name:"test"}],
    transcript:async id=>({session:id,messages:[],running:false,stats:{}}),
    currentModel:async()=>({provider:"ollama",model:"test",tools:["read"]}),
    selectModel:async(id,p,m)=>({provider:p,model:m,id}),
    configureRuntimeKey:async(provider,key)=>{calls.push(["runtime-key",provider,key]);return {provider,registered:true,scope:"memory"};},
    removeRuntimeKey:async provider=>({provider,registered:false,scope:"memory"}),
    send:async(...args)=>{calls.push(args);return {status:"completed",answer:"pi"};},
    abort:async id=>({status:"aborted",session:id}),
    resources:async()=>({
      activeTools:["read"],tools:[{name:"read",exposure:"direct"}],
      skills:[{name:"example-skill",description:"Pi indexed skill"}],
      extensions:[{path:"builtin:mcp",tools:[],commands:[]}],
      prompts:[],contextFiles:["AGENTS.md"],diagnostics:[]
    }),
    watch:async(_id,_cb)=>()=>{}
  };
  const server=makeHttpServer(pi);
  server.listen(0,"127.0.0.1");await once(server,"listening");
  const base="http://127.0.0.1:"+server.address().port;
  try{
    assert.equal((await(await fetch(base+"/api/health")).json()).runtime,"pi-coding-agent");
    assert.deepEqual((await(await fetch(base+"/api/sessions")).json()).sessions,["general"]);
    const sent=await fetch(base+"/api/sessions/general/messages",{method:"POST",
      headers:{"content-type":"application/json"},body:JSON.stringify({text:"look at source"})});
    assert.equal(sent.status,200);
    assert.deepEqual(calls,[["general","look at source"]]);
    const model=await fetch(base+"/api/sessions/general/model",{method:"POST",
      headers:{"content-type":"application/json"},body:JSON.stringify({provider:"ollama",model:"test"})});
    assert.equal((await model.json()).model,"test");
    const auth=await fetch(base+"/api/models/runtime-key",{method:"POST",
      headers:{"content-type":"application/json"},
      body:JSON.stringify({provider:"ollama",key:"test-key-only"})});
    assert.equal(auth.status,200);
    const authBody=await auth.text();
    assert.ok(!authBody.includes("test-key-only"),"No credential bytes in HTTP response");
    assert.equal(JSON.parse(authBody).scope,"memory");
    const resources=await fetch(base+"/api/sessions/general/resources");
    assert.equal(resources.status,200);
    const catalog=await resources.json();
    assert.equal(catalog.skills[0].name,"example-skill");
    assert.equal(catalog.extensions[0].path,"builtin:mcp");
    const stop=await fetch(base+"/api/sessions/general/abort",{method:"POST"});
    assert.equal((await stop.json()).status,"aborted");
    const foreign=await fetch(base+"/api/sessions",{headers:{origin:"http://evil.example"}});
    assert.equal(foreign.status,403);
    const invalid=await fetch(base+"/api/sessions/general/messages",{method:"POST",
      headers:{"content-type":"application/json"},body:"{broken"});
    assert.equal(invalid.status,400);
  }finally{server.close();await once(server,"close");}
});
