/** The Rust request boundary owns action intent and tool selection. */
export type ConversationMode='auto'|'chat'|'agent'
export function routeWithTools(mode:ConversationMode,toolsEnabled:boolean):boolean {
 return toolsEnabled&&mode!=='chat'
}
