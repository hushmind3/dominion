/** A checked toggle is not activation while a Skill remains in draft state.
 * The Rust skill runtime rejects draft/deleted/archived/superseded statuses.
 */
export type SkillActivationState={enabled?:boolean;status?:string}
const inactive=new Set(['draft','deleted','archived','superseded'])
export function isSkillActive(skill:SkillActivationState):boolean{
 return skill.enabled===true&&!inactive.has(skill.status||'')
}
export function toggledSkill<T extends SkillActivationState>(skill:T):T{
 const active=isSkillActive(skill)
 return {...skill,enabled:!active,status:active?'draft':'approved'}
}
