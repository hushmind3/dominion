// A presentation-only adapter over native AgentSession/SessionManager methods.
// No custom compaction, plan runner, retry state, memory DB or agent state.
export function requireIdle(state){
  if(state.working||!state.session.isIdle)
    throw Object.assign(new Error("Pi session busy; wait or stop first"),{status:409});
}
export function thinkingLevels(state){
  return state.session.getAvailableThinkingLevels();
}
export function setThinking(state,level){
  requireIdle(state);
  const allowed=thinkingLevels(state);
  if(!allowed.includes(level))
    throw Object.assign(new Error("Unsupported Pi thinking level: "+String(level)),{status:400});
  state.session.setThinkingLevel(level);
  return {thinking:state.session.thinkingLevel,available:allowed};
}
export async function compact(state){
  requireIdle(state);
  state.working=true;
  try{
    await state.session.compact();
    return {status:"compacted",stats:state.session.getSessionStats()};
  }finally{state.working=false;}
}
export async function reload(state){
  requireIdle(state);
  state.working=true;
  try{
    await state.session.reload();
    return {status:"reloaded",activeTools:state.session.getActiveToolNames()};
  }finally{state.working=false;}
}
export function sessionTree(state){
  // Return no raw messages, prompts, or tool args via the tree endpoint.
  const manager=state.session.sessionManager;
  const root=manager.getTree();
  const nodes=[];
  const todo=[...root.map(n=>({node:n,depth:0}))];
  while(todo.length&&nodes.length<500){
    const {node,depth}=todo.shift();
    nodes.push({id:node.entry.id,parentId:node.entry.parentId,
      type:node.entry.type,timestamp:node.entry.timestamp,
      label:node.label??null,depth});
    todo.push(...node.children.map(child=>({node:child,depth:depth+1})));
  }
  return {nodes,leafId:manager.getLeafId(),truncated:todo.length>0};
}
export async function navigate(state,entryId){
  requireIdle(state);
  if(typeof entryId!=="string"||!/^[A-Za-z0-9_-]{1,80}$/.test(entryId))
    throw Object.assign(new Error("Invalid Pi tree entry ID"),{status:400});
  const result=await state.session.navigateTree(entryId);
  return {status:result.cancelled?"cancelled":"navigated",leafId:state.session.sessionManager.getLeafId()};
}
