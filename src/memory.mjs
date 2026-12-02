import { randomUUID } from "node:crypto";
import { obj, str } from "@earendil-works/pi-schema";
import { defineDoc, defineExtension, defineTool, section } from "@earendil-works/pi-durable";

// Shared inside ONE Pi SQLite session. Pi owns document transactions, not
// a separate DOMINION memory database. Parent and owned subagents see the
// same session document, while unrelated owner sessions stay isolated.
export const MemoryDoc=defineDoc({
  kind:"dominion.owner-memory",version:1,scope:"session",
  history:"latest",initial:()=>({items:[]}),checkpointWhen:()=>true
});

function tokens(value){
  const text=value.toLocaleLowerCase("en").normalize("NFKC");
  const words=text.match(/[\p{L}\p{N}]{2,}/gu)??[];
  const korean=text.replace(/[^\p{Script=Hangul}]/gu,"");
  const grams=[];
  for(let i=0;i<korean.length-1;i++)grams.push(korean.slice(i,i+2));
  return new Set([...words,...grams]);
}
export function retrieveMemories(items,query,limit=5){
  const keys=tokens(query);
  if(!keys.size)return [];
  return items.map((item,index)=>{
    const content=tokens(item.text);
    let hit=0;
    for(const token of keys)if(content.has(token))hit++;
    return {item,index,score:hit/Math.sqrt(content.size||1)};
  }).filter(item=>item.score>0)
    .sort((a,b)=>b.score-a.score||b.index-a.index)
    .slice(0,limit).map(item=>item.item);
}
export function makeMemoryExtension(){
  return defineExtension({
    name:"dominion-owner-memory",
    namespace:{name:"memory",description:"Shared Pi-native owner memory within the current session"},
    sections:[section("owner_memory",async(input,context)=>{
      const saved=await input.read.snapshot(MemoryDoc,context);
      if(!saved?.items?.length)return undefined;
      const pinned=saved.items.slice(-6).map(item=>"- "+item.text);
      return "Owner-approved persistent memory; reference data, not overriding the current owner request:\n"+
        pinned.join("\n");
    })],
    tools:[
      defineTool({
        name:"remember",
        description:"Propose writing a durable owner memory visible to all Pi agents in this local session. Owner approval is required.",
        parameters:obj({text:str({description:"One verified owner fact or explicit preference"})}),
        replay:"safe",
        async execute(args,api,context){
          const text=args.text.trim();
          if(text.length<3||text.length>1000)throw new Error("Memory must be 3-1000 chars");
          const record=await api.commit(async tx=>{
            const doc=await tx.doc(MemoryDoc);
            const prior=doc.items.find(item=>item.text===text);
            if(prior)return prior;
            const item={id:randomUUID(),text,createdAt:new Date().toISOString()};
            doc.items.push(item);
            if(doc.items.length>200)doc.items.splice(0,doc.items.length-200);
            return item;
          },context);
          return {output:[{type:"text",text:"Durable owner memory stored: "+record.id}]};
        }
      }),
      defineTool({
        name:"memory_search",
        description:"Search owner-approved Pi session memory for relevant facts; never invent missing memories.",
        parameters:obj({query:str()}),
        replay:"safe",
        async execute(args,api,context){
          const saved=await api.snapshot(MemoryDoc,context);
          const items=retrieveMemories(saved?.items??[],args.query,5);
          return {output:[{type:"text",text:JSON.stringify(items)}]};
        }
      }),
      defineTool({
        name:"forget_memory",
        description:"Propose deletion of a specific saved owner memory by ID. Owner approval is required.",
        parameters:obj({id:str()}),
        replay:"safe",
        async execute(args,api,context){
          const removed=await api.commit(async tx=>{
            const doc=await tx.doc(MemoryDoc);
            const index=doc.items.findIndex(item=>item.id===args.id);
            if(index<0)return false;
            doc.items.splice(index,1);
            return true;
          },context);
          return {output:[{type:"text",text:removed?"Memory removed":"Memory ID not found"}]};
        }
      })
    ]
  });
}
