import {NativeComputerSettings,NativeRemoteHosts,NativeNotifications} from './NativeAdvancedSettings'
import {NativeLiveVoiceSettings} from './live/NativeLiveVoice'
import {useCallback,useEffect,useState,type ReactNode} from 'react'
import {Button,SelectInput,TextArea,TextInput,PageContainer} from '../components/Primitives'
import {Panel,FormField,Headline,refresh} from '../components/UI'
import {piInvoke,onNative,setDesktopWorkspace,selectedWorkspace} from '../pi-desktop'
import {ExtensionPackagesPanel} from '../pages/extensions/ExtensionPackagesPanel'

const errorText=(e:unknown)=>e instanceof Error?e.message:String(e)
const confirmDelete=(name:string)=>confirm(name+'을(를) 삭제하시겠습니까?')
const statusText=(s:string)=>({ready:'연결됨',running:'실행 중',queued:'대기',completed:'완료',failed:'실패',error:'오류',idle:'대기',disabled:'비활성',interrupted:'중단',waiting_permission:'승인 대기',cancelled:'취소',aborted:'중단'} as Record<string,string>)[s]||s
function useHost(loader:()=>Promise<any>,key=''){
 const [data,setData]=useState<any>(null),[error,setError]=useState(''),[busy,setBusy]=useState(false),[loading,setLoading]=useState(true)
 const load=useCallback(async()=>{setLoading(true);try{setData(await loader());setError('')}catch(e){setError(errorText(e))}finally{setLoading(false)}},[key])
 useEffect(()=>{void load()},[load])
 const act=async(fn:()=>Promise<unknown>,reload=true)=>{setBusy(true);setError('');try{await fn();if(reload)await load();refresh()}catch(e){setError(errorText(e))}finally{setBusy(false)}}
 return {data,error,busy,loading,load,act,setError}
}
function Block({title,children,actions}:{title:string;children:ReactNode;actions?:ReactNode}){
 return <Panel className="p-4 space-y-3"><div className="flex flex-wrap gap-2 items-center"><h3 className="font-bold text-sm flex-1">{title}</h3>{actions}</div>{children}</Panel>
}
function Feedback({host}:{host:ReturnType<typeof useHost>}){return <>{host.error&&<p role="alert" className="rounded-lg bg-rose-50 p-3 text-xs text-rose-800 whitespace-pre-wrap">{host.error}</p>}{host.loading&&<p role="status" className="text-xs text-muted">원본 호스트에서 불러오는 중…</p>}</>}
function Item({name,description,children}:{name:string;description?:string;children?:ReactNode}){return <div className="flex flex-wrap items-center gap-2 border-t border-divider py-2"><div className="min-w-[160px] flex-1"><strong className="text-sm break-all">{name}</strong>{description&&<p className="text-xs text-muted break-words">{description}</p>}</div>{children}</div>}
function Toggle({checked,disabled,onChange,label}:{checked:boolean;disabled?:boolean;onChange:(v:boolean)=>void;label:string}){return <label className="flex items-center gap-2 text-xs"><input type="checkbox" checked={checked} disabled={disabled} onChange={e=>onChange(e.target.checked)}/>{label}</label>}
function OpenSession({id,onOpen}:{id?:string;onOpen:(id:string)=>void}){return id?<Button size="sm" onClick={()=>onOpen(id)}>세션 열기</Button>:null}
const globalQuery={level:'global'}
const capQuery=(x:any)=>({level:x.level||'global',...(x.projectPath?{projectPath:x.projectPath}:{})})
const split=(v:string)=>v.split(',').map(s=>s.trim()).filter(Boolean)

const apiStyles=[['chat_completions','OpenAI Chat Completions'],['responses','OpenAI Responses'],['anthropic_messages','Anthropic Messages'],['google_generative_ai','Google Generative AI'],['opencode_go','OpenCode Go']]
const levels=['off','minimal','low','medium','high','xhigh','max']
type ProviderEdit={id?:string;name:string;baseUrl:string;apiStyle:string;key:string;noKey:boolean;enabled:boolean;vendorKey:string;models:any[]}
const newProvider=():ProviderEdit=>({name:'',baseUrl:'',apiStyle:'chat_completions',key:'',noKey:false,enabled:true,vendorKey:'custom',models:[]})
export function NativeModels(){
 const h=useHost(async()=>({providers:(await piInvoke('providersList')).providers,settings:await piInvoke('settingsGet')}))
 const [edit,setEdit]=useState<ProviderEdit|null>(null),[discover,setDiscover]=useState<any[]>([]),[report,setReport]=useState(''),[binding,setBinding]=useState<any>(null)
 const update=(patch:Partial<ProviderEdit>)=>setEdit(e=>e?{...e,...patch}:e)
 const begin=(p?:any)=>{setDiscover([]);setBinding(null);setReport('');setEdit(p?{id:p.id,name:p.name,baseUrl:p.baseUrl||'',apiStyle:p.apiStyle||'chat_completions',key:'',noKey:p.authKind==='none',enabled:p.enabled,vendorKey:p.vendorKey||'custom',models:p.models||[]}:newProvider())}
 const save=()=>void h.act(async()=>{
  if(!edit)return
  if(!edit.name.trim()||!edit.baseUrl.trim()||!edit.models.length)throw Error('이름, API 주소, 모델 1개 이상을 등록하세요.')
  const url=new URL(edit.baseUrl);if(!['http:','https:'].includes(url.protocol)||url.username||url.password)throw Error('HTTP(S) API 주소만 사용하세요.')
  const input={name:edit.name.trim(),baseUrl:edit.baseUrl.trim(),apiStyle:edit.apiStyle,vendorKey:edit.apiStyle==='opencode_go'?'opencode-go':edit.vendorKey,type:'openai_compatible',protocol:'openai_compatible',authKind:edit.noKey?'none':'api_key_and_base_url',models:edit.models,...(!edit.noKey&&edit.key.trim()?{secretValue:edit.key.trim()}:{}),...(edit.id?{id:edit.id,enabled:edit.enabled}:{})}
  await piInvoke(edit.id?'providersUpdate':'providersCreate',input);setEdit(null);setBinding(null);setDiscover([])
 })
 const lookup=()=>void h.act(async()=>{
  if(!edit)return
  const stored=h.data?.providers?.find((p:any)=>p.id===edit.id)
  const unchanged=stored&&stored.baseUrl===edit.baseUrl&&stored.apiStyle===edit.apiStyle&&!edit.key
  const r=await piInvoke('providersListModels',unchanged?{providerId:edit.id,source:'refresh'}:{baseUrl:edit.baseUrl,apiKey:edit.key,apiStyle:edit.apiStyle,source:'refresh'})
  setDiscover(r.models||[]);setReport('조회 출처: '+r.source+(r.error?' · '+r.error:''))
 },false)
 const makeBinding=(m?:any)=>setBinding({id:m?.modelId||'',alias:'',contextWindow:m?.limit?.context||'',maxTokens:m?.limit?.output||'',thinkingLevels:m?.reasoning?['off','low','medium','high']:['off'],defaultThinkingLevel:'omit',availableForSubagents:false,contextWindowSource:'user',maxTokensSource:'user'})
 const saveBinding=()=>{try{
  if(!edit||!binding||!binding.id.trim())throw Error('모델 ID를 입력하세요.')
  const c=Number(binding.contextWindow),m=Number(binding.maxTokens);if(!Number.isSafeInteger(c)||!Number.isSafeInteger(m)||c<1||m<1||m>c)throw Error('모델의 실제 컨텍스트·최대 출력 토큰 값을 입력하세요.')
  const next={...binding,id:binding.id.trim(),contextWindow:c,maxTokens:m,contextWindowSource:'user',maxTokensSource:'user'}
  update({models:[...edit.models.filter(x=>x.id!==binding.originalId&&x.id!==next.id),Object.fromEntries(Object.entries(next).filter(([k])=>k!=='originalId'))]});setBinding(null)
 }catch(e){h.setError(errorText(e))}}
 return <div className="space-y-4">
 <Block title="모델 공급자" actions={<Button onClick={()=>begin()} disabled={h.busy}>API 추가</Button>}>
 <Feedback host={h}/>
 {(h.data?.providers||[]).map((p:any)=><div key={p.id} className="rounded-xl border border-divider p-3 space-y-2"><Item name={p.name} description={(p.hasOauth?'구독 계정 · ':'')+(p.baseUrl||p.vendorKey)+' · '+(p.enabled?'활성':'비활성')}>
 {!p.hasOauth&&!p.ownerPluginId&&<Button size="sm" onClick={()=>begin(p)}>설정</Button>}
 <Button size="sm" disabled={h.busy} onClick={()=>void h.act(async()=>{const r=await piInvoke('providersTest',p.id);if(!r.ok)throw Error(r.message||'연결 검사 실패');setReport('연결 검사: '+p.name+' · '+(r.network||'설정 확인'))},false)}>연결 검사</Button>
 {!p.hasOauth&&!p.ownerPluginId&&<Button size="sm" variant="danger" disabled={h.busy} onClick={()=>{if(confirmDelete(p.name))void h.act(()=>piInvoke('providersDelete',p.id))}}>삭제</Button>}
 </Item>{(p.models||[]).map((m:any)=><Item key={m.id} name={m.alias||m.id} description={'컨텍스트 '+m.contextWindow+' · 출력 '+m.maxTokens}>
 <Toggle label="하위 에이전트 모델" checked={m.availableForSubagents===true} disabled={h.busy||Boolean(p.ownerPluginId)} onChange={v=>void h.act(()=>piInvoke('providersUpdate',{id:p.id,models:p.models.map((x:any)=>x.id===m.id?{...x,availableForSubagents:v}:x)}))}/>
 <Button size="sm" disabled={h.busy||!p.enabled} variant={h.data.settings?.defaultProviderId===p.id&&h.data.settings?.defaultModelId===m.id?'primary':'secondary'} onClick={()=>void h.act(()=>piInvoke('settingsSet',{defaultProviderId:p.id,defaultModelId:m.id}))}>기본 모델</Button>
 <a className="text-xs text-brand" href={'#/chat?provider='+encodeURIComponent(p.id)+'&model='+encodeURIComponent(m.id)}>대화</a></Item>)}</div>)}
 {report&&<p role="status" className="text-xs text-muted">{report}</p>}
 </Block>
 {edit&&<Block title={edit.id?'공급자 편집':'새 공급자'} actions={<Button size="sm" onClick={()=>setEdit(null)}>닫기</Button>}>
 <div className="grid gap-3 sm:grid-cols-2"><FormField label="이름"><TextInput value={edit.name} onChange={e=>update({name:e.target.value})}/></FormField><FormField label="API 주소"><TextInput value={edit.baseUrl} onChange={e=>update({baseUrl:e.target.value})} placeholder="http://127.0.0.1:11434/v1"/></FormField><FormField label="API 프로토콜"><SelectInput value={edit.apiStyle} onChange={e=>update({apiStyle:e.target.value})}>{apiStyles.map(([id,label])=><option key={id} value={id}>{label}</option>)}</SelectInput></FormField><FormField label="API 키"><TextInput type="password" autoComplete="off" value={edit.key} disabled={edit.noKey} onChange={e=>update({key:e.target.value})} placeholder={edit.id?'비워 두면 기존 키 유지':'키 입력'}/></FormField></div>
 <div className="flex flex-wrap gap-2"><Toggle checked={edit.noKey} label="인증 없는 API (로컬 등)" onChange={v=>update({noKey:v})}/>{edit.id&&<Toggle checked={edit.enabled} label="활성" onChange={v=>update({enabled:v})}/>}<Button size="sm" onClick={lookup} disabled={h.busy}>모델 목록 검색</Button><Button size="sm" onClick={()=>makeBinding()}>모델 직접 입력</Button></div>
 {discover.length>0&&<div className="max-h-52 overflow-auto border rounded-lg border-divider">{discover.map(m=><Item key={m.modelId} name={m.displayName||m.modelId}><Button size="sm" onClick={()=>makeBinding(m)}>선택</Button></Item>)}</div>}
 {edit.models.map(m=><Item key={m.id} name={m.alias||m.id} description={m.contextWindow+' / '+m.maxTokens}><Button size="sm" onClick={()=>setBinding({...m,originalId:m.id})}>편집</Button><Button size="sm" variant="danger" onClick={()=>update({models:edit.models.filter(x=>x.id!==m.id)})}>제거</Button></Item>)}
 {binding&&<div className="border rounded-xl border-divider p-3 space-y-2"><FormField label="실제 모델 ID"><TextInput value={binding.id} onChange={e=>setBinding({...binding,id:e.target.value})}/></FormField><FormField label="별칭"><TextInput value={binding.alias||''} onChange={e=>setBinding({...binding,alias:e.target.value})}/></FormField><div className="grid grid-cols-2 gap-2"><FormField label="컨텍스트 토큰"><TextInput type="number" value={binding.contextWindow} onChange={e=>setBinding({...binding,contextWindow:e.target.value})}/></FormField><FormField label="최대 출력 토큰"><TextInput type="number" value={binding.maxTokens} onChange={e=>setBinding({...binding,maxTokens:e.target.value})}/></FormField></div><div className="flex flex-wrap gap-2">{levels.map(l=><Toggle key={l} label={l} checked={(binding.thinkingLevels||[]).includes(l)} onChange={v=>setBinding({...binding,thinkingLevels:v?[...(binding.thinkingLevels||[]),l]:(binding.thinkingLevels||[]).filter((x:string)=>x!==l)})}/>)}</div><FormField label="기본 추론 수준"><SelectInput value={binding.defaultThinkingLevel||'omit'} onChange={e=>setBinding({...binding,defaultThinkingLevel:e.target.value})}><option value="omit">공급자 기본값</option>{(binding.thinkingLevels||[]).map((x:string)=><option key={x}>{x}</option>)}</SelectInput></FormField><div className="flex gap-3 flex-wrap"><Toggle checked={binding.availableForSubagents===true} label="하위 에이전트에 허용" onChange={v=>setBinding({...binding,availableForSubagents:v})}/><Toggle checked={binding.nativeWebSearch===true} label="공급자 네이티브 웹 검색" onChange={v=>setBinding({...binding,nativeWebSearch:v})}/></div><Button size="sm" onClick={saveBinding}>모델 설정 적용</Button></div>}
 <Button variant="primary" disabled={h.busy||Boolean(binding)} onClick={save}>공급자 저장</Button></Block>}
 <NativeOAuth/>
 </div>
}
function NativeOAuth(){
 const h=useHost(async()=>(await piInvoke('providersOauthVendors')).vendors)
 const [events,setEvents]=useState<Record<string,any>>({}),[values,setValues]=useState<Record<string,string>>({})
 useEffect(()=>onNative('providersOauth',e=>{if(!e?.loginId)return;setEvents(old=>({...old,[e.loginId]:e}));if(e.kind==='done'){void h.load();refresh('/api/providers','/api/agents')}}),[])
 return <Block title="공식 계정 연결 · OAuth"><Feedback host={h}/>
 {(h.data||[]).map((v:any)=><Item key={v.vendorId} name={v.name} description={v.isSubscription?'구독 계정':'공급자 로그인'}><Button size="sm" disabled={h.busy} onClick={()=>void h.act(async()=>{const r=await piInvoke('providersOauthStart',v.vendorId);setEvents(old=>old[r.loginId]?old:{...old,[r.loginId]:{kind:'starting',loginId:r.loginId,vendorId:v.vendorId}})},false)}>{v.loginLabel||'로그인'}</Button>{v.accounts?.map((a:any)=><Button key={a.providerId} size="sm" variant="danger" onClick={()=>{if(confirmDelete(a.accountLabel||v.name))void h.act(()=>piInvoke('providersOauthDelete',a.providerId))}}>{a.accountLabel||'계정'} {a.connected?'연결됨':'연결 해제'} · 삭제</Button>)}</Item>)}
 {Object.values(events).map(e=><div key={e.loginId} className="rounded-xl border border-divider p-3 space-y-2 text-xs"><strong>{e.vendorId} · {e.kind}</strong>{e.message&&<p>{e.message}</p>}{(e.url||e.verificationUri)&&<p className="break-all">{e.url||e.verificationUri}</p>}{e.userCode&&<strong>인증 코드: {e.userCode}</strong>}{e.kind==='prompt'&&<><p>{e.request.message}</p>{e.request.type==='select'?<SelectInput value={values[e.loginId]||''} onChange={x=>setValues(o=>({...o,[e.loginId]:x.target.value}))}><option value="">선택</option>{e.request.options?.map((o:any)=><option key={o.id} value={o.id}>{o.label}</option>)}</SelectInput>:<TextInput type={e.request.type==='secret'?'password':'text'} value={values[e.loginId]||''} onChange={x=>setValues(o=>({...o,[e.loginId]:x.target.value}))}/>}<Button size="sm" disabled={h.busy} onClick={()=>void h.act(async()=>{await piInvoke('providersOauthRespond',{loginId:e.loginId,promptId:e.request.promptId,value:values[e.loginId]||''});setValues(o=>({...o,[e.loginId]:''}))},false)}>응답</Button></>}{!['done','error','cancelled'].includes(e.kind)&&<Button size="sm" onClick={()=>void h.act(()=>piInvoke('providersOauthCancel',e.loginId),false)}>취소</Button>}</div>)}
 </Block>
}
function NativeMcp(){
 const h=useHost(()=>piInvoke('mcpList',globalQuery))
 const [text,setText]=useState(''),[report,setReport]=useState(''),[edit,setEdit]=useState<any>(null)
 useEffect(()=>onNative('mcpOauth',e=>{setReport([e.kind,e.message,e.url].filter(Boolean).join(' · '));if(['done','error','cancelled'].includes(e.kind))void h.load()}),[])
 const save=()=>void h.act(async()=>{if(!edit?.id?.trim())throw Error('MCP ID를 입력하세요.');const {argsText,envText,headersText,...rest}=edit;const input={...rest,level:'global',...(rest.transport==='stdio'?{args:JSON.parse(argsText||'[]'),env:JSON.parse(envText||'{}')}:{headers:JSON.parse(headersText||'{}')})};await piInvoke('mcpUpsert',input);setEdit(null)})
 return <Block title="MCP 서버" actions={<Button size="sm" onClick={()=>setEdit({id:'',label:'',transport:'http',url:'',command:'',argsText:'[]',envText:'{}',headersText:'{}',enabled:true})}>서버 추가</Button>}>
 <Feedback host={h}/>{(h.data?.servers||[]).map((s:any)=>{const status=h.data.statuses?.find((v:any)=>v.serverId===s.id);return <Item key={(s.projectPath||'')+s.id} name={s.label||s.id} description={statusText(status?.state||'idle')+' · '+(status?.toolCount??0)+'개 도구'+(status?.message?' · '+status.message:'')}>
 <Toggle label="활성" checked={s.enabled} disabled={h.busy} onChange={v=>void h.act(()=>piInvoke('mcpSetEnabled',{id:s.id,enabled:v,...capQuery(s)}))}/><Button size="sm" disabled={h.busy} onClick={()=>void h.act(async()=>{const r=await piInvoke('mcpTest',{id:s.id,...capQuery(s)});setReport(statusText(r.status?.state||'')+' · '+(r.status?.message||''))})}>테스트</Button>{s.transport==='http'&&<Button size="sm" onClick={()=>void h.act(()=>piInvoke('mcpOauthStart',{id:s.id,...capQuery(s)}),false)}>OAuth</Button>}<Button size="sm" onClick={()=>setEdit({...s,argsText:JSON.stringify(s.args||[]),envText:JSON.stringify(s.env||{}),headersText:JSON.stringify(s.headers||{})})}>편집</Button><Button size="sm" variant="danger" onClick={()=>{if(confirmDelete(s.label||s.id))void h.act(()=>piInvoke('mcpRemove',{id:s.id,...capQuery(s)}))}}>삭제</Button>{status?.toolNames?.length>0&&<details className="w-full text-xs"><summary>도구 목록</summary>{status.toolNames.join(', ')}</details>}</Item>})}
 {edit&&<div className="space-y-2 border rounded-xl border-divider p-3"><FormField label="서버 ID"><TextInput value={edit.id} onChange={e=>setEdit({...edit,id:e.target.value})}/></FormField><FormField label="이름"><TextInput value={edit.label||''} onChange={e=>setEdit({...edit,label:e.target.value})}/></FormField><SelectInput value={edit.transport} onChange={e=>setEdit({...edit,transport:e.target.value})}><option value="http">HTTP</option><option value="stdio">stdio</option></SelectInput>{edit.transport==='http'?<><FormField label="주소"><TextInput value={edit.url||''} onChange={e=>setEdit({...edit,url:e.target.value})}/></FormField><FormField label="HTTP 헤더 JSON"><TextArea value={edit.headersText} onChange={e=>setEdit({...edit,headersText:e.target.value})}/></FormField></>:<><FormField label="실행 명령"><TextInput value={edit.command||''} onChange={e=>setEdit({...edit,command:e.target.value})}/></FormField><FormField label="인자 JSON 배열"><TextArea value={edit.argsText} onChange={e=>setEdit({...edit,argsText:e.target.value})}/></FormField><FormField label="환경 변수 JSON"><TextArea value={edit.envText} onChange={e=>setEdit({...edit,envText:e.target.value})}/></FormField></>}<Button disabled={h.busy} onClick={save}>저장</Button><Button variant="ghost" onClick={()=>setEdit(null)}>취소</Button></div>}
 <FormField label="MCP 설정 JSON 가져오기"><TextArea value={text} onChange={e=>setText(e.target.value)} placeholder='{"mcpServers":{}}'/></FormField><Button disabled={!text.trim()||h.busy} onClick={()=>void h.act(async()=>{const r=await piInvoke('mcpImport',{text});setReport('가져온 서버 '+(r.imported?.length||0)+'개'+(r.failed?.length?' · 실패: '+r.failed.map((x:any)=>x.id+': '+x.reason).join('; '):''));setText('')})}>가져오기</Button>{report&&<p className="text-xs text-muted break-all">{report}</p>}
 </Block>
}
function NativeSkills(){
 const h=useHost(async()=>({builtins:(await piInvoke('skillBuiltinList')).builtins,skills:(await piInvoke('skillList',globalQuery)).skills}))
 const [edit,setEdit]=useState<any>(null),[report,setReport]=useState('')
 const start=(s:any)=>void h.act(async()=>{const r=await piInvoke('skillRead',{id:s.id,...capQuery(s)});setEdit({...s,body:r.body||''})},false)
 return <Block title="스킬 · 원본 Skill Registry" actions={<><Button size="sm" onClick={()=>setEdit({name:'',description:'',body:''})}>새 스킬</Button><Button size="sm" onClick={()=>void h.act(async()=>{const r=await piInvoke('skillImport',{level:'global',sourceKind:'dir',mode:'copy'});setReport(r.canceled?'취소':(r.failed?.length?r.failed.map((f:any)=>f.error).join('; '):'가져오기 완료'))})}>폴더 가져오기</Button></>}>
 <Feedback host={h}/>
 {(h.data?.builtins||[]).map((s:any)=><Item key={'builtin-'+s.id} name={s.name} description={s.description}><Toggle checked={s.enabled} label="기본 스킬" disabled={h.busy} onChange={v=>void h.act(()=>piInvoke('skillBuiltinSetEnabled',{id:s.id,enabled:v}))}/></Item>)}
 {(h.data?.skills||[]).map((s:any)=><Item key={s.id} name={s.name} description={s.description}><Toggle checked={s.enabled} label="활성" disabled={h.busy} onChange={v=>void h.act(()=>piInvoke('skillSetEnabled',{id:s.id,enabled:v,...capQuery(s)}))}/><Button size="sm" onClick={()=>start(s)}>편집</Button><Button size="sm" variant="danger" onClick={()=>{if(confirmDelete(s.name))void h.act(()=>piInvoke('skillRemove',{id:s.id,...capQuery(s)}))}}>삭제</Button></Item>)}
 {edit&&<div className="space-y-2 rounded-xl border border-divider p-3"><FormField label="이름"><TextInput value={edit.name} onChange={e=>setEdit({...edit,name:e.target.value})}/></FormField><FormField label="설명"><TextInput value={edit.description||''} onChange={e=>setEdit({...edit,description:e.target.value})}/></FormField><FormField label="스킬 본문"><TextArea rows={8} value={edit.body||''} onChange={e=>setEdit({...edit,body:e.target.value})}/></FormField><Button disabled={h.busy||!edit.name.trim()} onClick={()=>void h.act(async()=>{await piInvoke(edit.id?'skillUpdate':'skillCreate',{...(edit.id?{id:edit.id}:{}),...capQuery(edit),name:edit.name,description:edit.description,body:edit.body});setEdit(null)})}>저장</Button><Button variant="ghost" onClick={()=>setEdit(null)}>취소</Button></div>}{report&&<p className="text-xs">{report}</p>}
 </Block>
}
function NativeAgents(){
 const h=useHost(async()=>({users:(await piInvoke('subagentList',globalQuery)).subagents,catalog:await piInvoke('subagentCatalog',{mode:'agent'}),providers:(await piInvoke('providersList')).providers}))
 const [edit,setEdit]=useState<any>(null)
 const modelOptions=(h.data?.providers||[]).flatMap((p:any)=>(p.models||[]).map((m:any)=>({key:p.id+'/'+m.id,label:p.name+' / '+(m.alias||m.id)})))
 return <div className="space-y-4"><Block title="하위 에이전트 · Task" actions={<Button size="sm" onClick={()=>setEdit({name:'',description:'',body:'',toolsText:'Read,Glob,Grep',model:'',fallbackText:'',thinkingLevel:''})}>에이전트 추가</Button>}>
 <Feedback host={h}/>{(h.data?.catalog?.builtins||[]).map((a:any)=><Item key={'built-'+a.name} name={a.name} description={a.description}><Toggle label="기본 에이전트" checked={a.enabled} disabled={h.busy} onChange={v=>void h.act(()=>piInvoke('subagentSetBuiltinEnabled',{id:a.name,enabled:v}))}/></Item>)}
 {(h.data?.users||[]).map((a:any)=><Item key={a.id} name={a.name} description={a.description+' · '+(a.model||'부모 모델')}><Toggle label="활성" checked={a.enabled} disabled={h.busy} onChange={v=>void h.act(()=>piInvoke('subagentSetEnabled',{id:a.id,enabled:v}))}/><Button size="sm" onClick={()=>void h.act(async()=>{const r=await piInvoke('subagentRead',a.id);setEdit({...a,body:r.body||'',toolsText:a.tools?.join(',')||'',fallbackText:a.fallbackModels?.join(',')||''})},false)}>편집</Button><Button size="sm" variant="danger" onClick={()=>{if(confirmDelete(a.name))void h.act(()=>piInvoke('subagentRemove',a.id))}}>삭제</Button></Item>)}
 {edit&&<div className="space-y-2 border rounded-xl border-divider p-3"><FormField label="에이전트 이름"><TextInput value={edit.name} onChange={e=>setEdit({...edit,name:e.target.value})}/></FormField><FormField label="역할 설명"><TextInput value={edit.description} onChange={e=>setEdit({...edit,description:e.target.value})}/></FormField><FormField label="지시문"><TextArea value={edit.body} rows={6} onChange={e=>setEdit({...edit,body:e.target.value})}/></FormField><FormField label="허용 도구 (쉼표 구분)"><TextInput value={edit.toolsText} onChange={e=>setEdit({...edit,toolsText:e.target.value})}/></FormField><FormField label="모델 고정"><SelectInput value={edit.model||''} onChange={e=>setEdit({...edit,model:e.target.value})}><option value="">부모 모델 사용</option>{modelOptions.map((m:any)=><option key={m.key} value={m.key}>{m.label}</option>)}</SelectInput></FormField><FormField label="대체 모델 순서 (공급자ID/모델ID, 쉼표 구분)"><TextInput value={edit.fallbackText} onChange={e=>setEdit({...edit,fallbackText:e.target.value})}/></FormField><FormField label="추론 수준"><SelectInput value={edit.thinkingLevel||''} onChange={e=>setEdit({...edit,thinkingLevel:e.target.value})}><option value="">부모 설정</option>{['omit',...levels].map(l=><option key={l}>{l}</option>)}</SelectInput></FormField><Button disabled={h.busy||!edit.name.trim()} onClick={()=>void h.act(async()=>{await piInvoke(edit.id?'subagentUpdate':'subagentCreate',{...(edit.id?{id:edit.id}:{}),name:edit.name,description:edit.description,body:edit.body,tools:split(edit.toolsText),model:edit.model||'',fallbackModels:split(edit.fallbackText),thinkingLevel:edit.thinkingLevel||''});setEdit(null)})}>저장</Button><Button variant="ghost" onClick={()=>setEdit(null)}>취소</Button></div>}
 </Block><NativeModes/><NativeInstructions/></div>
}
function NativeModes(){
 const h=useHost(()=>piInvoke('modesCatalog'))
 const [id,setId]=useState(''),[source,setSource]=useState(''),[report,setReport]=useState('')
 return <Block title="사용자 실행 모드">
 <Feedback host={h}/>{(h.data?.modes||[]).map((m:any)=><Item key={m.id} name={m.label||m.id} description={m.description}><Button size="sm" onClick={()=>void h.act(async()=>{const r=await piInvoke('modesRead',m.id);setId(m.id);setSource(r.source||'')},false)}>정의 읽기</Button></Item>)}
 <FormField label="모드 ID"><TextInput value={id} onChange={e=>setId(e.target.value)} placeholder="review-workflow"/></FormField><FormField label="원본 모드 정의 (Markdown)"><TextArea rows={8} value={source} onChange={e=>setSource(e.target.value)}/></FormField><div className="flex flex-wrap gap-2"><Button disabled={!id||h.busy} onClick={()=>void h.act(async()=>{const r=await piInvoke('modesValidate',{id,source});setReport(r.ok?'검증 통과':(r.errors||[]).join('\n'));},false)}>검증</Button><Button disabled={!id||!source||h.busy} onClick={()=>void h.act(async()=>{const r=await piInvoke('modesValidate',{id,source});if(!r.ok)throw Error((r.errors||[]).join('\n'));await piInvoke('modesWrite',{id,source});setReport('저장 완료')})}>저장</Button>{id&&!['agent','plan','goal'].includes(id)&&<Button variant="danger" onClick={()=>{if(confirmDelete(id))void h.act(async()=>{await piInvoke('modesDelete',id);setId('');setSource('')})}}>삭제</Button>}</div>{report&&<pre className="whitespace-pre-wrap text-xs">{report}</pre>}
 </Block>
}
function NativeInstructions(){
 const h=useHost(()=>piInvoke('agentInstructionsGet',selectedWorkspace()?{projectPath:selectedWorkspace()}:{}))
 const [scope,setScope]=useState<'global'|'project'>('global'),[content,setContent]=useState('')
 useEffect(()=>{setContent(h.data?.[scope]?.content||'')},[h.data,scope])
 return <Block title="AGENTS.md 지시문"><Feedback host={h}/><SelectInput value={scope} onChange={e=>setScope(e.target.value as 'global'|'project')}><option value="global">전역</option><option value="project" disabled={!selectedWorkspace()}>선택 프로젝트</option></SelectInput><TextArea rows={8} value={content} onChange={e=>setContent(e.target.value)}/><Button disabled={h.busy} onClick={()=>void h.act(()=>piInvoke('agentInstructionsSave',{scope,content,...(scope==='project'?{projectPath:selectedWorkspace()}:{})}))}>지시문 저장</Button></Block>
}
function NativeProjects({onOpen}:{onOpen:(id:string)=>void}){
 const h=useHost(async()=>({projects:(await piInvoke('projectList')).projects,groups:(await piInvoke('projectGroupList')).groups,sessions:(await piInvoke('sessionList')).sessions}))
 const [workspace,setWorkspace]=useState(selectedWorkspace)
 const select=(path:string)=>{setDesktopWorkspace(path);setWorkspace(path)}
 return <Block title="프로젝트와 작업 세션" actions={<Button size="sm" onClick={()=>void h.act(async()=>{const r=await piInvoke('projectPickFolders');if(!r.folders?.length)return;const folders=r.folders;const name=folders[0].split(/[\\/]/).filter(Boolean).at(-1)||'Project';await piInvoke('projectGroupCreate',{name,folders});select(folders[0])})}>프로젝트 폴더 등록</Button>}><Feedback host={h}/><p className="text-xs text-muted">새 세션 작업 폴더: {workspace||'미선택'}</p>
 {(h.data?.groups||[]).map((g:any)=><Item key={g.id} name={g.name} description={g.roots?.map((r:any)=>r.path).join(' · ')}><Button size="sm" variant={workspace===g.primaryPath?'primary':'secondary'} onClick={()=>select(g.primaryPath)}>작업 폴더 선택</Button><Button size="sm" onClick={()=>void h.act(()=>piInvoke('projectOpenFolder',g.primaryPath),false)}>폴더 열기</Button></Item>)}
 {(h.data?.sessions||[]).filter((s:any)=>!s.scheduledRun).map((s:any)=><Item key={s.id} name={s.title} description={s.projectPath||s.mode}><OpenSession id={s.id} onOpen={onOpen}/></Item>)}
 </Block>
}
function NativeMemory(){
 const [path,setPath]=useState(selectedWorkspace)
 const h=useHost(async()=>path?piInvoke('projectMemoryGet',{projectPath:path}):null,path)
 const [entries,setEntries]=useState<any[]>([])
 useEffect(()=>{setEntries(h.data?.memory?.entries||(h.data?.memory?.content?[{id:crypto.randomUUID(),title:'기존 기억',content:h.data.memory.content}]:[]))},[h.data])
 return <Block title="프로젝트 장기 기억" actions={<Button size="sm" onClick={()=>void h.act(async()=>{const r=await piInvoke('projectPickFolders');if(r.folders?.[0]){setPath(r.folders[0]);setDesktopWorkspace(r.folders[0])}},false)}>폴더 선택</Button>}>
 <p className="text-xs text-muted">{path||'프로젝트 폴더를 선택하세요.'}</p><Feedback host={h}/>{entries.map((e,i)=><div className="rounded-xl border border-divider p-3 space-y-2" key={e.id}><TextInput value={e.title} onChange={x=>setEntries(old=>old.map((r,j)=>j===i?{...r,title:x.target.value}:r))}/><TextArea value={e.content} onChange={x=>setEntries(old=>old.map((r,j)=>j===i?{...r,content:x.target.value}:r))}/><Button size="sm" variant="danger" onClick={()=>setEntries(old=>old.filter((_,j)=>j!==i))}>항목 제거</Button></div>)}<div className="flex gap-2"><Button disabled={!path} onClick={()=>setEntries(old=>[...old,{id:crypto.randomUUID(),title:'',content:''}])}>기억 추가</Button><Button variant="primary" disabled={!path||h.busy||h.loading} onClick={()=>void h.act(()=>piInvoke('projectMemorySave',{projectPath:path,entries}))}>기억 저장</Button></div></Block>
}
function NativeScheduled({onOpen}:{onOpen:(id:string)=>void}){
 const h=useHost(async()=>({tasks:(await piInvoke('scheduledList')).tasks,runs:(await piInvoke('scheduledListRuns',{limit:100})).runs}))
 const [edit,setEdit]=useState<any>(null)
 const save=()=>void h.act(async()=>{
  const hour=Number(edit.hour),minute=Number(edit.minute),interval=Number(edit.interval)
  if(!edit.prompt?.trim())throw Error('작업 지시문을 입력하세요.')
  if(!Number.isInteger(hour)||hour<0||hour>23||!Number.isInteger(minute)||minute<0||minute>59)throw Error('시간 형식 오류')
  if(edit.cadence==='interval'&&(!Number.isInteger(interval)||interval<5||interval>1440))throw Error('간격은 5~1440분')
  const {hour:_h,minute:_m,interval:_i,weekday,...rest}=edit
  await piInvoke(edit.id?'scheduledUpdate':'scheduledCreate',{...rest,permissionMode:'ask',schedule:{hour,minute,weekday:Number(weekday||0),...(edit.cadence==='interval'?{intervalMinutes:interval}:{})}})
  setEdit(null)
 })
 return <Block title="예약 작업 · 원본 스케줄러" actions={<Button size="sm" onClick={()=>setEdit({title:'',prompt:'',cadence:'manual',hour:9,minute:0,weekday:0,interval:60,workspacePath:selectedWorkspace(),enabled:true})}>예약 추가</Button>}>
 <Feedback host={h}/>{(h.data?.tasks||[]).map((t:any)=><Item key={t.id} name={t.title} description={t.cadence+' · '+(t.nextRunAt||'수동 실행')}><Toggle label="활성" checked={t.enabled} disabled={h.busy} onChange={v=>void h.act(()=>piInvoke('scheduledUpdate',{id:t.id,enabled:v}))}/><Button size="sm" onClick={()=>void h.act(async()=>{const r=await piInvoke('scheduledExecute',t.id);if(r.sessionId)onOpen(r.sessionId)})}>실행</Button><Button size="sm" onClick={()=>setEdit({id:t.id,title:t.title,prompt:t.prompt,cadence:t.cadence,workspacePath:t.workspacePath||'',enabled:t.enabled,hour:t.schedule?.hour??9,minute:t.schedule?.minute??0,weekday:t.schedule?.weekday??0,interval:t.schedule?.intervalMinutes??60})}>편집</Button><Button size="sm" variant="danger" onClick={()=>{if(confirmDelete(t.title))void h.act(()=>piInvoke('scheduledDelete',t.id))}}>삭제</Button></Item>)}
 {edit&&<div className="space-y-2 border rounded-xl border-divider p-3"><FormField label="작업 이름"><TextInput value={edit.title} onChange={e=>setEdit({...edit,title:e.target.value})}/></FormField><FormField label="실행 지시"><TextArea value={edit.prompt} onChange={e=>setEdit({...edit,prompt:e.target.value})}/></FormField><FormField label="실행 주기"><SelectInput value={edit.cadence} onChange={e=>setEdit({...edit,cadence:e.target.value})}>{[['manual','수동'],['hourly','매시간'],['interval','간격'],['daily','매일'],['weekly','매주']].map(([v,l])=><option key={v} value={v}>{l}</option>)}</SelectInput></FormField><div className="grid gap-2 grid-cols-2"><FormField label="시"><TextInput type="number" min={0} max={23} value={edit.hour} onChange={e=>setEdit({...edit,hour:e.target.value})}/></FormField><FormField label="분"><TextInput type="number" min={0} max={59} value={edit.minute} onChange={e=>setEdit({...edit,minute:e.target.value})}/></FormField></div>{edit.cadence==='weekly'&&<SelectInput value={edit.weekday} onChange={e=>setEdit({...edit,weekday:e.target.value})}>{['월','화','수','목','금','토','일'].map((v,i)=><option value={i} key={i}>{v}</option>)}</SelectInput>}{edit.cadence==='interval'&&<FormField label="간격 (분)"><TextInput type="number" min={5} max={1440} value={edit.interval} onChange={e=>setEdit({...edit,interval:e.target.value})}/></FormField>}<p className="text-xs text-muted">작업 폴더: {edit.workspacePath||'임시 작업 공간'} · 기본 실행 권한: 승인 요청</p><Button onClick={save} disabled={h.busy}>저장</Button><Button variant="ghost" onClick={()=>setEdit(null)}>취소</Button></div>}
 <h4 className="text-xs font-bold mt-4">최근 실행</h4>{(h.data?.runs||[]).map((r:any)=><Item key={r.id} name={h.data.tasks.find((t:any)=>t.id===r.taskId)?.title||r.taskId} description={statusText(r.status)+' · '+r.startedAt+(r.errorCode?' · '+r.errorCode:'')}><OpenSession id={r.sessionId} onOpen={onOpen}/></Item>)}
 </Block>
}
function NativeRuntimeSettings(){
 const h=useHost(async()=>({settings:await piInvoke('settingsGet'),shells:await piInvoke('commandShellList'),speech:await piInvoke('speechGetStatus'),providers:(await piInvoke('providersList')).providers}))
 const [say,setSay]=useState(''),[audio,setAudio]=useState(''),[transcript,setTranscript]=useState('')
 const s=h.data?.settings
 const change=(key:string,value:unknown)=>void h.act(()=>piInvoke('settingsSet',{[key]:value}))
 const speech=(role:string,patch:any)=>{const next={...(s?.speech||{})};next[role]={...next[role],...patch};change('speech',next)}
 const models=(h.data?.providers||[]).flatMap((p:any)=>(p.models||[]).map((m:any)=>({providerId:p.id,modelId:m.id,label:p.name+' / '+m.id})))
 return <div className="space-y-4"><Block title="PI-Desktop 실행 설정"><Feedback host={h}/>{s&&<>{[['infiniteProviderRetry','공급자 오류 무한 재시도'],['backgroundJobContinuationEnabled','백그라운드 결과 이어서 실행'],['codemodeEnabled','CodeMode 도구 실행'],['foregroundCacheWarmingEnabled','전경 컨텍스트 캐시 준비'],['keepAwakeWhileRunning','실행 중 절전 방지'],['scheduledTasksEnabled','예약 작업 사용']].map(([key,label])=><Toggle key={key} checked={key==='scheduledTasksEnabled'?s[key]!==false:s[key]===true} label={label} disabled={h.busy} onChange={v=>change(key,v)}/>)}<FormField label="전역 기본 권한"><SelectInput value={s.defaultPermissionMode||'ask'} disabled={h.busy} onChange={e=>{if(e.target.value==='auto'&&!confirm('기본 권한을 자동 승인으로 변경하시겠습니까?'))return;change('defaultPermissionMode',e.target.value)}}><option value="ask">승인 요청</option><option value="accept-edits">편집 허용</option><option value="auto">자동 승인</option></SelectInput></FormField><FormField label="명령 셸"><SelectInput value={s.defaultCommandShell||h.data.shells?.effective?.id||''} onChange={e=>change('defaultCommandShell',e.target.value)}>{(h.data.shells?.choices||[]).map((v:any)=><option key={v.id} value={v.id} disabled={!v.available}>{v.label||v.id}</option>)}</SelectInput></FormField></>}</Block>
 <Block title="음성 입력·출력 공급자">
 {s&&(['transcribe','synthesize'] as const).map(role=><div key={role} className="space-y-2"><h4 className="text-xs font-bold">{role==='transcribe'?'음성 → 텍스트':'텍스트 → 음성'}</h4><SelectInput value={s.speech?.[role]?JSON.stringify([s.speech[role].providerId,s.speech[role].modelId]):''} onChange={e=>{if(!e.target.value)return;const [providerId,modelId]=JSON.parse(e.target.value);const protocol=h.data.speech.protocols?.find((p:any)=>p.roles?.includes(role))?.id;if(!protocol){h.setError('사용 가능한 음성 프로토콜 없음');return}speech(role,{providerId,modelId,protocol})}}><option value="">모델 선택</option>{models.map((m:any)=><option key={m.providerId+'/'+m.modelId} value={JSON.stringify([m.providerId,m.modelId])}>{m.label}</option>)}</SelectInput>{s.speech?.[role]&&<SelectInput value={s.speech[role].protocol} onChange={e=>speech(role,{protocol:e.target.value})}>{(h.data.speech.protocols||[]).filter((p:any)=>p.roles?.includes(role)).map((p:any)=><option key={p.id} value={p.id}>{p.label}</option>)}</SelectInput>}<p className="text-xs text-muted">{h.data.speech?.[role]?.available?'사용 가능':'공급자 설정 필요'}</p></div>)}
 <FormField label="음성 변환 테스트"><TextArea value={say} onChange={e=>setSay(e.target.value)}/></FormField><Button disabled={!say.trim()||!h.data?.speech?.synthesize?.available||h.busy} onClick={()=>void h.act(async()=>{const r=await piInvoke('speechSynthesize',{text:say});if(!r.dataUrl)throw Error('재생 데이터 한도 초과: '+r.path);setAudio(r.dataUrl)},false)}>음성 생성</Button>{audio&&<audio controls src={audio} className="w-full"/>}
 <FormField label="음성 파일 변환"><input type="file" accept="audio/*" disabled={!h.data?.speech?.transcribe?.available||h.busy} onChange={e=>{const file=e.target.files?.[0];if(!file)return;void h.act(async()=>{const path=(window as any).piDesktop?.getDroppedFilePath?.(file);if(!path)throw Error('원본 파일 경로를 확인하지 못했습니다.');const r=await piInvoke('speechTranscribe',{path,mimeType:file.type,language:'ko'});setTranscript(r.text)},false)}}/></FormField>{transcript&&<TextArea readOnly value={transcript}/>}
 </Block></div>
}
export function NativeCollaboration({onOpen,onSettings,onBack}:{onOpen:(id:string)=>void;onSettings?:()=>void;onBack?:()=>void}){
 const h=useHost(()=>piInvoke('sessionCollaborationList'))
 const [detail,setDetail]=useState<any>(null)
 useEffect(()=>{const id=setInterval(()=>void h.load(),3000);return()=>clearInterval(id)},[])
 return <PageContainer><Headline title="에이전트 협업" description="원본 호스트가 관리하는 독립 세션과 실제 작업·결과를 확인합니다." actions={<>{onBack&&<Button onClick={onBack}>대화</Button>}{onSettings&&<Button onClick={onSettings}>설정</Button>}</>}/><Block title="전체 협업 세션"><Feedback host={h}/>{(h.data?.sessions||[]).map((s:any)=><Item key={s.sessionId} name={s.title} description={statusText(s.status)+(s.createdBySession?' · 부모 '+s.createdBySession.title:'')}><Button size="sm" onClick={()=>void h.act(async()=>setDetail(await piInvoke('sessionCollaboration',{sessionId:s.sessionId})),false)}>상세</Button><OpenSession id={s.sessionId} onOpen={onOpen}/></Item>)}{detail&&<div className="rounded-xl border border-divider p-3 space-y-2"><strong>{detail.title} · {statusText(detail.status)}</strong>{detail.currentTask&&<p className="whitespace-pre-wrap text-xs">{detail.currentTask.text}</p>}{detail.result&&<pre className="max-h-52 overflow-auto whitespace-pre-wrap text-xs">{detail.result.text||detail.result.error}</pre>}{detail.recentExchanges?.map((m:any)=><Item key={m.messageId} name={m.peer?.title||m.kind} description={statusText(m.status)+' · '+m.preview}/>)}<Button onClick={()=>setDetail(null)}>닫기</Button></div>}</Block></PageContainer>
}
export function NativeSettingsPage({page,onOpen}:{page:string;onOpen:(id:string)=>void}){
 const [tab,setTab]=useState('plugins')
 return <PageContainer><div className="space-y-4">
 {page==='models'?<NativeModels/>:page==='agents'?<NativeAgents/>:page==='memory'?<><NativeMemory/><NativeInstructions/></>:page==='home'?<><NativeProjects onOpen={onOpen}/><NativeRemoteHosts onOpen={onOpen}/></>:page==='activity'?<><NativeScheduled onOpen={onOpen}/><NativeNotifications onOpen={onOpen}/></>:page==='settings'?<><NativeRuntimeSettings/><NativeLiveVoiceSettings/><NativeComputerSettings/></>:<><div className="flex gap-2 flex-wrap">{[['plugins','플러그인'],['mcp','MCP'],['skills','스킬']].map(([id,label])=><Button key={id} size="sm" variant={tab===id?'primary':'secondary'} onClick={()=>setTab(id)}>{label}</Button>)}</div>{tab==='plugins'?<ExtensionPackagesPanel/>:tab==='mcp'?<NativeMcp/>:<NativeSkills/>}</>}
 </div></PageContainer>
}
