import { mkdir,readdir } from "node:fs/promises";
import { sessionName } from "../config.mjs";
import { piEvent } from "./presentation.mjs";
const openStockPiSession=async(...args)=>{
  const {openStockPiSession:factory}=await import("./session-factory.mjs");
  return factory(...args);
};

export function createSessionStore(config,{factory=openStockPiSession,models}){
  const openSessions=new Map(),opening=new Map();
  let closed=false;
  async function open(id){
    sessionName(id);
    if(closed)throw Error("Pi adapter is closing");
    if(openSessions.has(id))return openSessions.get(id);
    if(opening.has(id))return opening.get(id);
    const pending=(async()=>{
      await mkdir(config.sessionDir,{recursive:true});
      const {session,resourceLoader,uiBridge}=await factory(config,id,await models());
      const listeners=new Set();
      const uiUnsubscribe=uiBridge?.subscribe(event=>{
        for(const listener of listeners){
          try{listener({...event,session:id});}catch(error){console.error("Pi UI listener error",error);}
        }
      });
      const unsubscribe=session.subscribe(event=>{
        const payload=piEvent(event,id);
        for(const listener of listeners){
          try{listener(payload);}catch(error){console.error("Pi UI listener error",error);}
        }
      });
      const state={id,session,resourceLoader,uiBridge,listeners,unsubscribe,uiUnsubscribe,working:false};
      openSessions.set(id,state);
      return state;
    })();
    opening.set(id,pending);
    try{return await pending;}finally{opening.delete(id);}
  }
  async function list(){
    const names=await readdir(config.sessionDir).catch(error=>{
      if(error.code==="ENOENT")return [];
      throw error;
    });
    return [...new Set([...openSessions.keys(),
      ...names.filter(n=>/^[a-zA-Z0-9_-]{1,64}\.jsonl$/.test(n)).map(n=>n.slice(0,-6))
    ])];
  }
  async function close(){
    closed=true;
    // Opening sessions must settle before final disposal.
    await Promise.allSettled([...opening.values()]);
    await Promise.allSettled([...openSessions.values()].map(async state=>{
      try{await state.session.abort();}
      finally{state.unsubscribe();state.uiUnsubscribe?.();state.uiBridge?.close();state.listeners.clear();state.session.dispose();}
    }));
    openSessions.clear();
  }
  return {open,list,close};
}
