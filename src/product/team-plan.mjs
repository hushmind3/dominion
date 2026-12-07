// Product DAG policy port: tools_team.rs / task_team_work.rs (2a3ce003).
import {validateArtifactPaths} from './remote-artifacts.mjs'
import {validateCriteria} from './verification.mjs'
const fail=m=>{throw Object.assign(Error(m),{status:400})}
export function parseTeamPlan(text,roster,{remote=false}={}){
 const start=text.indexOf('{'),end=text.lastIndexOf('}');if(start<0||end<start)fail('Lead가 작업 계획 JSON을 반환하지 않았습니다.')
 let parsed;try{parsed=JSON.parse(text.slice(start,end+1))}catch{fail('Lead 작업 계획 JSON 오류')}
 const nodes=parsed?.tasks;if(!Array.isArray(nodes)||!nodes.length||nodes.length>8)fail('작업은 1~8개여야 합니다.')
 const ids=new Set()
 const tasks=nodes.map(n=>{
  if(!n||typeof n.id!=='string'||!/^[a-zA-Z0-9_-]{1,48}$/.test(n.id)||ids.has(n.id))fail('중복 또는 잘못된 작업 ID')
  ids.add(n.id)
  if(!roster.includes(n.agentId))fail('선택한 Worker 범위 밖의 에이전트')
  if(typeof n.prompt!=='string'||!n.prompt.trim()||Buffer.byteLength(n.prompt)>4000)fail('작업 지시는 1~4000바이트')
  if(n.remoteWorkerId!=null||!remote&&n.artifactPaths!=null)fail('현재 이식 범위는 로컬 팀입니다.')
  if(n.readOnly!==undefined&&typeof n.readOnly!=='boolean')fail('readOnly 형식 오류')
  const dependsOn=n.dependsOn??[]
  if(!Array.isArray(dependsOn)||dependsOn.some(x=>typeof x!=='string')||new Set(dependsOn).size!==dependsOn.length)fail('선행 작업 형식 오류')
  const successCriteria=validateCriteria(n.successCriteria)
  const readOnly=n.readOnly!==false
  if(!readOnly&&!successCriteria.length)fail('Writer는 명시적인 완료 조건이 필요합니다.')
  if(readOnly&&successCriteria.some(c=>c.type==='command_succeeded'||c.type==='tool_succeeded'&&!['read','ls','grep','find'].includes(c.tool)))fail('읽기 전용 작업의 검증 조건 오류')
  const artifactPaths=remote?validateArtifactPaths(n.artifactPaths,readOnly):undefined
  if(remote&&(readOnly?successCriteria.length:successCriteria.some(c=>!['file_exists','file_changed','file_contains','file_equals'].includes(c.type)||!artifactPaths.includes(c.path))))fail('원격 완료 조건은 지정 산출물의 파일 조건만 허용합니다.')
  if(remote&&!readOnly&&artifactPaths.some(p=>!successCriteria.some(c=>c.path===p)))fail('각 원격 산출물의 완료 조건 필요')
  return {id:n.id,agentId:n.agentId,...(remote?{artifactPaths}:{}),prompt:n.prompt,dependsOn,readOnly,successCriteria,status:'assigned',verified:false}
 })
 for(const n of tasks)if(n.dependsOn.some(d=>!ids.has(d)||d===n.id))fail('존재하지 않거나 자기 자신인 선행 작업')
 const done=new Set()
 while(done.size<tasks.length){const ready=tasks.filter(n=>!done.has(n.id)&&n.dependsOn.every(d=>done.has(d)));if(!ready.length)fail('작업 의존성 순환');for(const n of ready)done.add(n.id)}
 return tasks
}
export function readyWave(tasks){
 const done=new Map(tasks.map(t=>[t.id,t]))
 const ready=tasks.filter(t=>t.status==='assigned'&&t.dependsOn.every(id=>{const p=done.get(id);return p?.status==='completed'&&(p.readOnly||p.verified)}))
 if(!ready.length)return []
 if(!ready[0].readOnly)return ready.slice(0,1)
 return ready.filter(t=>t.readOnly).slice(0,4)
}
export function planPrompt(goal,workers){
 return ['사용자 목표:',goal,'선택된 Worker 목록(JSON): '+JSON.stringify(workers.map(a=>({id:a.id,name:a.name,description:a.description}))), '실행하지 말고 1~8개 작업의 DAG를 계획하세요. 독립 조사 작업은 readOnly:true, 실제 변경은 readOnly:false로 명시하고 검증 조건을 지정하세요. 선택된 ID만 사용하고 순환 의존성을 만들지 마세요. JSON 객체 하나만 반환하세요.', '형식: {"tasks":[{"id":"research","agentId":"선택된 ID","prompt":"구체적인 지시","dependsOn":[],"readOnly":true,"successCriteria":[]}]}. Writer의 successCriteria는 file_exists/file_absent/file_changed/file_contains/file_equals/tool_succeeded/command_succeeded와 해당 필드(path,contains,content,tool,command)만 허용합니다. 모델이 제안한 계획은 실행 권한이 아닙니다.'].join('\n\n')
}
