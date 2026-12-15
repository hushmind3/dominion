import {uiExtraKo,type UiExtraKey} from './i18n/uiExtraKo.ts'
import {uiExtraEn} from './i18n/uiExtraEn.ts'
import catalog from '../../assets/tool-catalog.ko.json' with {type:'json'}
const tools=catalog as Record<string,{label:string;description:string}>
// Direct pack lookup (not tx) so node-run unit tests can import this
// module without the React/i18n index chain. setLocale persists the
// same localStorage key, so the fallback follows the UI language.
const fallback=(key:UiExtraKey):string=>{
 try{if(localStorage.getItem('dominion.locale')==='en')return uiExtraEn[key]}catch{}
 return uiExtraKo[key]
}
export function toolLabel(name:unknown):string {
 return typeof name==='string'&&tools[name]?tools[name].label:fallback('toolpres.extension.tool.3bbf64')
}
export function toolDescription(name:unknown):string {
 return typeof name==='string'&&tools[name]?tools[name].description:fallback('toolpres.extension.description.5ce606')
}
export function knownTool(name:unknown):boolean {return typeof name==='string'&&Object.hasOwn(tools,name)}
