import catalog from '../../assets/tool-catalog.ko.json' with {type:'json'}
const tools=catalog as Record<string,{label:string;description:string}>
export function toolLabel(name:unknown):string {
 return typeof name==='string'&&tools[name]?tools[name].label:'확장 도구'
}
export function toolDescription(name:unknown):string {
 return typeof name==='string'&&tools[name]?tools[name].description:'연결된 확장 기능이 제공하는 작업을 수행합니다.'
}
export function knownTool(name:unknown):boolean {return typeof name==='string'&&Object.hasOwn(tools,name)}
