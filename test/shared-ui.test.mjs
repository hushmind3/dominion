import test from "node:test";
import assert from "node:assert/strict";
import {makeSharedUiRoutes} from "../src/shared-ui.mjs";
const config={enableActions:false};
function fakeResponse(){return {writeHead(){this.headersSent=true},write(){},end(){this.writableEnded=true},once(){}}}
function fixture(){
 const calls=[];const pi={
  list:async()=>["one"], availableModels:async()=>[{provider:"local",id:"m",name:"Model"}],
  currentModel:async()=>({provider:"local",model:"m",thinkingLevels:["off"]}),
  transcript:async()=>({running:false,messages:[{id:0,role:"user",text:"hello"}],stats:{tokens:{total:12}}}),
  selectModel:async(...args)=>{calls.push(["select",...args]);return {provider:args[1],model:args[2]}},
  watch:async()=>()=>{}, send:async(id,text)=>{calls.push(["send",id,text]);return {status:"completed",messages:[{id:1,role:"assistant"}]}}
 };
 const send=(res,status,data)=>Object.assign(res,{status,data});
 const shared=makeSharedUiRoutes(pi,config,{send,readJson:async req=>req.body});
 async function call(path,method="GET",body){const res=fakeResponse();await shared({method,body},res,new URL("http://localhost/api/shared"+path));return res}
 return {calls,call};
}
test("shared UI projects real Pi models, transcript and usage",async()=>{
 const {call}=fixture();assert.equal((await call("/providers/local/models")).data[0].id,"m");
 assert.equal((await call("/sessions")).data[0].id,"one");
 assert.equal((await call("/sessions/one/messages")).data[0].content,"hello");
 assert.equal((await call("/sessions/one/usage")).data.totalTokens,12);
});
test("shared UI delegates messages and refuses unsupported routes",async()=>{
 const {call,calls}=fixture();await call("/chat","POST",{sessionId:"one",input:"work",providerId:"local",model:"m"});
 assert.deepEqual(calls,[["send","one","work"]]);
 assert.equal((await call("/rooms")).status,501);
 assert.equal((await call("/chat","POST",{sessionId:"one",input:"work",webSearch:true})).status,501);
});
