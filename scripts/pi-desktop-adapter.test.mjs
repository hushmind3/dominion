// Contract test: deterministic fake IPC responses only. Actual host/sidecar
// execution is verified separately by unmodified upstream E2E.
import test from 'node:test';
import assert from 'node:assert/strict';
import {nativeFetch,nativeStream,isPiDesktop,getNativePermission,setNativePermission} from '../web/src/pi-desktop.ts';
const calls=[],listeners=new Map(),kv=new Map();
const row={id:'fixture-session',title:'Fixture',mode:'agent',providerId:'p',modelId:'local-model',permissionMode:'ask',source:'desktop',messages:[]};
const provider={id:'p',name:'Fixture',enabled:true,baseUrl:'http://127.0.0.1:11434/v1',models:[{id:'local-model',thinkingLevels:['off']}],authKind:'none'};
const handlers={
 sessionList:()=>({sessions:[row],runningSessionIds:[row.id]}),
 sessionGet:()=>({session:row}),
 providersList:()=>({providers:[provider]}),
 settingsGet:()=>({defaultProviderId:'p',defaultModelId:'local-model'}),
 sessionCreate:()=>({session:row}),
 sessionConfigure:(_id,config)=>{Object.assign(row,config);return {session:row}},
 agentGetStatus:()=>({status:{isRunning:false}}),
 pendingInteractive:()=>({permissions:[{requestId:'q',toolName:'Task',argsPreview:{}}]}),
 toolResolvePermission:()=>({}),
 agentPrompt:()=>{
  for(const event of [{type:'message_update',message:{role:'assistant'},deltaText:'answer'}, {type:'message_end',message:{role:'assistant',id:'saved'}},{type:'agent_end'}]){
   for(const fn of listeners.get('agentMessage')||[])fn({sessionId:row.id,turnId:'turn',event});
  }
  return {accepted:true,turnId:'turn'};
 },
 sessionCollaborationList:()=>({sessions:[{sessionId:'child',createdBySession:{sessionId:row.id},status:'running'}]})
};
globalThis.localStorage={getItem:k=>kv.get(k)||null,setItem:(k,v)=>kv.set(k,v)};
globalThis.window={location:{href:'http://127.0.0.1:4333/'},piDesktop:{
 channels:{invoke:Object.fromEntries(Object.keys(handlers).map(k=>[k,k])),event:{agentMessage:'agentMessage'}},
 invoke:async(k,...args)=>{calls.push([k,...args]);return {ok:true,data:handlers[k](...args)}},
 on:(k,fn)=>{if(!listeners.has(k))listeners.set(k,new Set());listeners.get(k).add(fn);return()=>listeners.get(k).delete(fn)}
}};
test('native provider and session projections use original IPC calls',async()=>{
 assert.equal(isPiDesktop(),true);
 const list=await(await nativeFetch('/api/providers')).json();assert.equal(list[0].local,true);
 assert.equal((await(await nativeFetch('/api/providers/p/models')).json())[0].id,'local-model');
 assert.equal((await(await nativeFetch('/api/sessions')).json())[0].id,row.id);
 assert.equal((await(await nativeFetch('/api/pi/collaborations')).json()).sessions[0].sessionId,'child');
 const denied=await nativeFetch('/api/unknown',{method:'POST',body:'{}'});assert.equal(denied.status,501);
});
test('approval and permissions delegate to actual host contract without widening by default',async()=>{
 const q=await(await nativeFetch('/api/approvals')).json();assert.equal(q[0].id,'q');
 await nativeFetch('/api/approvals',{method:'POST',body:JSON.stringify({id:'q',allow:true})});
 assert.deepEqual(calls.at(-1),['toolResolvePermission',{requestId:'q',decision:'allow-once'}]);
 assert.equal(await getNativePermission(undefined),'ask');
 await setNativePermission(row.id,'accept-edits');assert.equal(row.permissionMode,'accept-edits');
});
test('subscribe before prompt acceptance; project real turn events and unsubscribe',async()=>{
 const events=[];
 await nativeStream({sessionId:row.id,conversationMode:'agent',toolsExecutionEnabled:true,providerId:'p',model:'local-model',input:'parallel work'},e=>events.push(e),new AbortController().signal);
 assert.deepEqual(events.map(e=>e.type),['text','assistant_saved','done']);
 assert.equal(listeners.get('agentMessage').size,0);
 assert.equal(calls.findLast(x=>x[0]==='agentPrompt')[1].content,'parallel work');
 await assert.rejects(()=>nativeStream({sessionId:row.id,conversationMode:'chat',toolsExecutionEnabled:false},()=>{},new AbortController().signal));
});
