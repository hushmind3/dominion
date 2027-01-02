/** The Rust request boundary owns action intent and tool selection. */
export type ConversationMode='auto'|'chat'|'agent'
export function routeWithTools(mode:ConversationMode,toolsEnabled:boolean):boolean {
 return toolsEnabled&&mode!=='chat'
}

// Explicit assistant routing retains the persona even on legacy PC engines
// that treat automatic greetings and disabled tools as anonymous chat.
export function assistantMode(agentId:string):ConversationMode {
 return agentId ? 'agent' : 'auto'
}
