import type {ModelOption} from '../api'
import {SelectInput} from './Primitives'
import {useLocale} from '../i18n'
import {tx,type UiExtraKey} from '../i18n/uiExtra'

const fallback = ['none','minimal','low','medium','high','xhigh','max','ultra']
export function reasoningOptions(model?:ModelOption, requireCatalog=false):string[] {
 return [...new Set(model?.reasoningEfforts ?? (requireCatalog ? [] : fallback))]
}
export function ReasoningSelect({value,onChange,model,requireCatalog=false,disabled=false,className='',label,defaultLabel}:{
 value:string;onChange:(value:string)=>void;model?:ModelOption;requireCatalog?:boolean;disabled?:boolean;className?:string;label?:string;defaultLabel?:string
}) {
 useLocale()
 const labels:Record<string,string>=Object.fromEntries(fallback.map(level=>[level,tx(('reasoning.level.'+level) as UiExtraKey)]))
 const options=reasoningOptions(model,requireCatalog)
 return <SelectInput aria-label={label||tx('reasoning.effort')} value={value} onChange={e=>onChange(e.target.value)} disabled={disabled} className={className}>
  <option value="">{defaultLabel||tx('reasoning.useDefault')}{model?.defaultReasoningEffort?` (${labels[model.defaultReasoningEffort]||model.defaultReasoningEffort})`:''}</option>
  {value&&!options.includes(value)&&<option value={value} disabled>{labels[value]||value} · {tx('reasoning.unavailable')}</option>}
  {options.map(effort=><option key={effort} value={effort}>{labels[effort]||effort}</option>)}
 </SelectInput>
}
