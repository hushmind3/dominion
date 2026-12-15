import {uiExtraKo1} from './uiExtraKo1.ts'
import {uiExtraKo2} from './uiExtraKo2.ts'
import {uiExtraKo3} from './uiExtraKo3.ts'
import {uiExtraKo4} from './uiExtraKo4.ts'

export const uiExtraKo = {...uiExtraKo1, ...uiExtraKo2, ...uiExtraKo3, ...uiExtraKo4}
export type UiExtraKey = keyof typeof uiExtraKo
