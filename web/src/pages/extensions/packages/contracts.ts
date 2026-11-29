export type {sdkVersion:1;id:string;name:string;version:string;description:string;runtime:'node'|'python'|'native';targets?:string[];artifact:{url:string;sha256:string};tools:Array<{name:string;description:string;parameters:unknown}>}
export type {manifest:Manifest;source:string;revision:string;compatible:boolean}
export type {id:string;manifest:Manifest;source:string;revision:string;enabled:boolean}
export type {items:Entry[];errors:Array<{source:string;error:string}>}
export type {id:string;enabled:boolean;compatible:boolean;integrityOk:boolean;runtimeOk:boolean;integrityError?:string|null;runtimeError?:string|null}
export type {urls:string[];githubDiscovery:boolean}
export type {bundleVersion:1;manifest:Manifest;artifactBase64:string}
export type {installedRevision:string;items:Entry[];reason:'local'|'source_disabled'|'checked'}
export type {kind:'catalog';entry:Entry}|{kind:'installed';id:string}|{kind:'local';bundle:ExtensionBundle}
export type 'install'|'enable'|'remove'|null
export const (source:string,en:boolean)=>source.startsWith('local:')?(en?'Local file':'로컬 파일'):source.startsWith('github:')?source.slice(7):source
export const (runtime:Manifest['runtime'])=>runtime==='node'?'Node.js':runtime==='python'?'Python':'Native'
