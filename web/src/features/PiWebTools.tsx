import {useEffect,useState} from 'react'
import {Button,Card,Inline,SelectInput,TextArea,TextInput} from '../components/Primitives'
import {piRequest,defaultCwd} from './pi/client'
const piApi=piRequest<any>

type Scope='global'|'project'
type McpServer={configKey:string;name:string;scope:Scope;enabled:boolean;validated:boolean;invalidError?:string;webPasswordField?:unknown;notAnObject?:boolean;exposure?:string;status?:{state:string;error?:string;stderr?:string;toolCount?:number;tools?:{name:string;exposure:string}[]}}
type McpOverview={mcp:{available:boolean;reason?:string};servers:McpServer[];files?:{scope:Scope;problem?:{reason:string}}[]}
type Skill={name:string;description:string;filePath:string;disableModelInvocation:boolean}
type ToolSettings={builtinTools:string[];isWindows:boolean;powerShellEnabled:boolean;codemode:'automatic'|'always';codemodeMode:{value:'on'|'only'};codemodeInlineBudget:{value?:number}}
type QueueModes={steeringMode:'one-at-a-time'|'all';followUpMode:'one-at-a-time'|'all'}
type SearchResult={package:string;installs:string;url:string}
const builtinNames=['read','grep','find','ls','edit','write','bash']
const errorText=(e:unknown)=>e instanceof Error?e.message:String(e)
const query=(cwd:string)=>'?cwd='+encodeURIComponent(cwd)

export function PiWebTools({section,workspace}:{workspace?:string;section:'extensions'|'general'}){
 const [cwd,setCwd]=useState(''),[error,setError]=useState(''),[busy,setBusy]=useState(false)
 const [mcp,setMcp]=useState<McpOverview>(),[skills,setSkills]=useState<Skill[]>(),[tools,setTools]=useState<ToolSettings>(),[queues,setQueues]=useState<QueueModes>()
 const [paste,setPaste]=useState(''),[name,setName]=useState(''),[undo,setUndo]=useState<{token:string;name:string}>(),[search,setSearch]=useState(''),[results,setResults]=useState<SearchResult[]>([]),[preview,setPreview]=useState<{name:string;content:string}>()
 const [tests,setTests]=useState<Record<string,{configKey:string;result:NonNullable<McpServer['status']>}>>({})
 async function load(dir:string){
  if(section==='extensions'){
   const [a,b]=await Promise.all([piApi('/api/mcp'+query(dir)),piApi('/api/skills'+query(dir))])
   setMcp(a);setSkills(b.skills)
  }else{
   const [a,b]=await Promise.all([piApi('/api/tools/settings'),piApi('/api/queue-modes')])
   setTools(a);setQueues(b)
  }
 }
 useEffect(()=>{let live=true;void (async()=>{try{const dir=workspace||await defaultCwd();if(!live)return;setCwd(dir);await load(dir)}catch(e){if(live)setError(errorText(e))}})();return()=>{live=false}},[section,workspace])
 async function run(fn:()=>Promise<void>,refresh=true){if(busy)return;setBusy(true);setError('');try{await fn();if(refresh)await load(cwd)}catch(e){setError(errorText(e));if(refresh)try{await load(cwd)}catch{}}finally{setBusy(false)}}
 function mcpAction(body:Record<string,unknown>){return piApi('/api/mcp','POST',{...body,cwd})}
 function toolChange(body:Record<string,unknown>){return run(async()=>{setTools(await piApi('/api/tools/settings','PUT',body))},false)}
 function queueChange(body:Partial<QueueModes>){return run(async()=>{setQueues(await piApi('/api/queue-modes','PUT',body))},false)}
 const disabled=busy||!cwd
 return <div className="space-y-4">
  <Inline><Button disabled={disabled} onClick={()=>void run(async()=>{setTests({})})}>원본 상태 새로고침</Button>{busy&&<span role="status">Pi 처리 중…</span>}</Inline>
  {error&&<p role="alert" className="rounded-lg bg-rose-50 p-3 text-rose-700 whitespace-pre-wrap break-words">{error}</p>}
  {section==='general'&&<>
   <Card className="space-y-3"><h3 className="font-semibold">Pi 기본 도구</h3>
   {!tools?<p>설정 조회 중</p>:<><div className="flex flex-wrap gap-3">{builtinNames.map(n=><label key={n} className="flex items-center gap-2"><input type="checkbox" checked={tools.builtinTools.includes(n)} disabled={disabled} onChange={e=>void toolChange({builtinTools:e.target.checked?[...tools.builtinTools,n]:tools.builtinTools.filter(x=>x!==n)})}/>{n}</label>)}</div>
   {tools.isWindows&&<label className="flex gap-2"><input type="checkbox" checked={tools.powerShellEnabled} disabled={disabled} onChange={e=>void toolChange({enabled:e.target.checked})}/> PowerShell 사용</label>}
   <label className="block">Code Mode 활성화<SelectInput aria-label="Code Mode 활성화" disabled={disabled} value={tools.codemode} onChange={e=>void toolChange({codemode:e.target.value})}><option value="automatic">자동</option><option value="always">항상</option></SelectInput></label>
   <label className="block">도구 노출 방식<SelectInput disabled={disabled} value={tools.codemodeMode.value} onChange={e=>void toolChange({codemodeMode:e.target.value})}><option value="on">직접 도구 및 Code Mode</option><option value="only">Code Mode 전용</option></SelectInput></label>
   <p className="text-xs text-muted">새 세션의 Pi 기본 설정입니다. 현재 세션의 선택과 프로젝트 설정은 Pi가 관리합니다.</p></>}</Card>
   <Card className="space-y-3"><h3 className="font-semibold">작업 메시지 큐</h3>{queues&&(['steeringMode','followUpMode'] as const).map(k=><label className="block" key={k}>{k==='steeringMode'?'방향 수정 처리':'후속 요청 처리'}<SelectInput aria-label={k==='steeringMode'?'방향 수정 처리':'후속 요청 처리'} disabled={disabled} value={queues[k]} onChange={e=>void queueChange({[k]:e.target.value as QueueModes[typeof k]})}><option value="one-at-a-time">한 번에 하나</option><option value="all">모두 처리</option></SelectInput></label>)}</Card>
  </>}
  {section==='extensions'&&<>
   <Card className="space-y-3"><h3 className="font-semibold">MCP 서버 관리</h3>
    {mcp&&!mcp.mcp.available&&<p role="alert">MCP 사용 불가: {mcp.mcp.reason}</p>}
    {mcp?.servers.length===0&&<p>등록된 서버 없음</p>}
    {mcp?.servers.map(s=>{const id=s.scope+':'+s.name,status=tests[id]?.configKey===s.configKey?tests[id].result:s.status,blocked=disabled||mcp?.mcp.available!==true;return <div key={id} className="rounded-xl border border-divider p-3 space-y-2">
      <Inline><strong>{s.name}</strong><span>{s.scope==='global'?'사용자':'프로젝트'} · {s.enabled?'활성':'비활성'}</span><span>{status?.state||'미검사'}</span></Inline>
      {s.invalidError&&<p role="alert">{s.invalidError}</p>}
      <Inline><Button disabled={blocked||!!s.notAnObject} onClick={()=>void run(async()=>{await mcpAction({action:s.enabled?'disable':'enable',scope:s.scope,name:s.name});setTests({})})}>{s.enabled?'비활성화':'활성화'}</Button>
      <Button disabled={blocked||!s.validated||!!s.invalidError||!!s.webPasswordField} onClick={()=>void run(async()=>{const d=await piApi('/api/mcp/test','POST',{scope:s.scope,name:s.name,cwd});setTests(old=>({...old,[id]:{configKey:d.configKey,result:d.result}}));if(d.result.state!=='connected')setError(d.result.error||d.result.state)})}>연결 테스트</Button>
      <Button variant="danger" disabled={blocked} onClick={()=>{if(confirm(s.name+' 서버 설정을 제거할까요?'))void run(async()=>{const d=await mcpAction({action:'remove',scope:s.scope,name:s.name});setUndo(d.undo);setTests({})})}}>제거</Button></Inline>
      {s.exposure&&<label className="block">도구 노출 방식<SelectInput disabled={blocked||!!s.invalidError} value={s.exposure} onChange={e=>{const exposure=e.target.value;void run(async()=>{await mcpAction({action:'set-exposure',scope:s.scope,name:s.name,exposure});setTests({})})}}>{['codemode','deferred','direct','hidden'].map(x=><option key={x} value={x}>{x}</option>)}</SelectInput></label>}
      {status?.error&&<p role="alert">{status.error}</p>}{status?.stderr&&<pre className="whitespace-pre-wrap break-all text-xs">{status.stderr}</pre>}
      {status?.toolCount!==undefined&&<p>서버 도구 {status.toolCount}개</p>}{status?.tools?.map(t=><div className="text-xs" key={t.name}>{t.name} · {t.exposure}</div>)}
     </div>})}
    {undo&&<Button disabled={disabled} onClick={()=>void run(async()=>{await mcpAction({action:'undo',token:undo.token});setUndo(undefined)})}>{undo.name} 제거 취소</Button>}
    <h4 className="font-semibold">사용자 MCP 서버 추가</h4><TextInput aria-label="MCP 서버 이름" value={name} onChange={e=>setName(e.target.value)} placeholder="서버 이름"/>
    <TextArea aria-label="MCP 서버 설정" value={paste} onChange={e=>setPaste(e.target.value)} placeholder={'Pi MCP JSON: {"command":"실행파일","args":[]}'}/>
    <Button variant="primary" disabled={disabled||!mcp?.mcp.available||!name.trim()||!paste.trim()} onClick={()=>{if(!confirm('입력한 MCP 설정을 사용자 프로필에 추가할까요? 신뢰하는 서버만 등록하세요.'))return;void run(async()=>{const parsed=JSON.parse(paste);if(!parsed||typeof parsed!=='object'||Array.isArray(parsed)||!('command' in parsed||'url' in parsed))throw Error('단일 Pi MCP 서버 JSON을 입력하세요.');await mcpAction({action:'add',text:JSON.stringify({mcpServers:{[name.trim()]:parsed}}),server:0,name:name.trim(),scope:'global',values:{},rawPi:true});setPaste('');setName('')})}}>MCP 서버 추가</Button>
   </Card>
   <Card className="space-y-3"><h3 className="font-semibold">Skills 관리</h3>{skills?.length===0&&<p>로드된 Skills 없음</p>}
    {skills?.map(s=><div className="rounded-xl border border-divider p-3 space-y-2" key={s.filePath}><strong>{s.name}</strong><p>{s.description}</p><Inline><Button disabled={disabled} onClick={()=>void run(async()=>{await piApi('/api/skills','PATCH',{cwd,filePath:s.filePath,disableModelInvocation:!s.disableModelInvocation})})}>{s.disableModelInvocation?'모델 자동 호출 허용':'모델 자동 호출 제한'}</Button><Button disabled={disabled} onClick={()=>void run(async()=>{const d=await piApi('/api/skills/content?'+new URLSearchParams({cwd,filePath:s.filePath}));setPreview({name:s.name,content:d.content})},false)}>원문 보기</Button></Inline></div>)}
    {preview&&<div className="rounded-xl border border-divider p-3"><Inline><strong>{preview.name}</strong><Button onClick={()=>setPreview(undefined)}>닫기</Button></Inline><pre className="max-h-80 overflow-auto whitespace-pre-wrap text-xs">{preview.content}</pre></div>}
    <Inline><TextInput aria-label="Skills 검색어" value={search} onChange={e=>setSearch(e.target.value)} placeholder="skills.sh 검색"/><Button disabled={disabled||!search.trim()} onClick={()=>void run(async()=>{const d=await piApi('/api/skills/search','POST',{query:search.trim()});setResults(d.results)},false)}>Skills 검색</Button></Inline>
    {results.map(s=><div key={s.package} className="flex flex-wrap items-center gap-2"><span>{s.package} · {s.installs}</span><Button disabled={disabled} onClick={()=>{if(confirm(s.package+' Skill을 설치할까요?'))void run(async()=>{const d=await piApi('/api/skills/install','POST',{package:s.package,scope:'global',cwd});if(!d.success)throw Error('설치 실패')})}}>설치</Button></div>)}
   </Card>
  </>}
 </div>
}
