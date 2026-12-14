import {getLocale} from './index.ts'
import {uiExtraKo,type UiExtraKey} from './uiExtraKo.ts'
import {uiExtraEn} from './uiExtraEn.ts'

export {uiExtraKo,uiExtraEn,type UiExtraKey}
export function tx(key: UiExtraKey, vars?: Record<string, string | number>): string {
  let text: string = (getLocale() === 'en' ? uiExtraEn : uiExtraKo)[key] ?? uiExtraKo[key] ?? key
  if (vars) for (const [name, value] of Object.entries(vars)) text = text.replaceAll('{' + name + '}', String(value))
  return text
}
