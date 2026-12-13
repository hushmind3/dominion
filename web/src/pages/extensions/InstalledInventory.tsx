/**
 * One inventory of everything already installed or registered, with the two
 * actions an owner needs to keep it current: turn it off (disconnect) and
 * remove it. Every entry here comes from the same APIs the detail screens use,
 * so this panel never invents a registry of its own.
 */
import {useState,type ReactNode} from 'react'
import {Check,LoaderCircle,Power,RefreshCw,Trash2} from 'lucide-react'
import {del,post} from '../../api'
import {Button} from '../../components/Primitives'
import {Notice,StateTag,useRemote} from '../../components/UI'
import {useLocale} from '../../i18n'

type Skill={id:string;name:string;instructions?:string;enabled?:boolean;status?:string;source?:string}
type McpServer={id:string;name?:string;transport?:string;url?:string;command?:string;args?:string[];enabled?:boolean;description?:string}
type HostPlugin={id:string;name:string;installed:boolean;enabled:boolean;removable?:boolean;state?:string;version?:string}
type SdkApp={id:string;manifest:{name:string;version:string;description?:string};enabled:boolean}

export function InstalledInventory(){
 const en=useLocale()==='en'
 const skills=useRemote<Skill[]>('/api/skills',[])
 const servers=useRemote<McpServer[]>('/api/mcp',[])
 const host=useRemote<{plugins:HostPlugin[]}>('/api/plugins/host/plugins',{plugins:[]})
 const apps=useRemote<SdkApp[]>('/api/extensions/apps',[])
 const [busy,setBusy]=useState('')
 const [error,setError]=useState('')
 const [notice,setNotice]=useState('')
 const installedPlugins=host.value.plugins.filter(item=>item.installed)
 const total=skills.value.length+servers.value.length+installedPlugins.length+apps.value.length
 const reload=()=>Promise.all([skills.reload(),servers.reload(),host.reload(),apps.reload()])
 const act=async(key:string,run:()=>Promise<unknown>,message:string)=>{
  if(busy)return
  setBusy(key);setError('');setNotice('')
  try{
   await run()
   await reload()
   // Listed catalogs and detail cards listen to this event, so the installed
   // state they show cannot drift from what was just changed here.
   window.dispatchEvent(new CustomEvent('dominion-data-change'))
   setNotice(message)
  }catch(e){setError((e as Error).message)}
  finally{setBusy('')}
 }
 const toggleSkill=(skill:Skill)=>act('skill:'+skill.id,
  ()=>post('/api/skills',{...skill,enabled:!skill.enabled,status:!skill.enabled?'approved':'draft'}),
  (skill.enabled?en?'Skill disabled:':'스킬을 껐어요: ':(en?'Skill enabled:':'스킬을 켰어요: '))+(skill.name||skill.id))
 const removeSkill=(skill:Skill)=>{
  if(!window.confirm((en?'Remove this skill? Its instructions are deleted. ':'이 스킬을 삭제할까요? 저장된 지침도 함께 지워집니다. ')+(skill.name||skill.id)))return
  void act('skill:'+skill.id,()=>del('/api/skills/'+encodeURIComponent(skill.id)),(en?'Skill removed: ':'스킬을 삭제했어요: ')+(skill.name||skill.id))
 }
 const toggleServer=(server:McpServer)=>act('mcp:'+server.id,
  ()=>post('/api/mcp',{...server,enabled:!server.enabled}),
  (server.enabled?en?'Server disconnected: ':'MCP 서버 연결을 해제했어요: ':(en?'Server connected: ':'MCP 서버를 연결했어요: '))+(server.name||server.id))
 const removeServer=(server:McpServer)=>{
  if(!window.confirm((en?'Remove this MCP server and its saved token? ':'MCP 서버를 삭제할까요? 저장된 인증 토큰도 함께 지워집니다. ')+(server.name||server.id)))return
  void act('mcp:'+server.id,()=>del('/api/mcp/'+encodeURIComponent(server.id)),(en?'Server removed: ':'MCP 서버를 삭제했어요: ')+(server.name||server.id))
 }
 const togglePlugin=(plugin:HostPlugin)=>act('plugin:'+plugin.id,
  ()=>post('/api/plugins/host/action',{method:'plugins.setEnabled',params:{pluginId:plugin.id,enabled:!plugin.enabled}}),
  (plugin.enabled?en?'Plugin disabled: ':'플러그인을 껐어요: ':(en?'Plugin enabled: ':'플러그인을 켰어요: '))+(plugin.name||plugin.id))
 const removePlugin=(plugin:HostPlugin)=>{
  if(!window.confirm((en?'Remove this plugin? ':'이 플러그인을 제거할까요? ')+(plugin.name||plugin.id)))return
  void act('plugin:'+plugin.id,()=>post('/api/plugins/host/action',{method:'plugins.uninstall',params:{pluginId:plugin.id}}),(en?'Plugin removed: ':'플러그인을 제거했어요: ')+(plugin.name||plugin.id))
 }
 const toggleApp=(app:SdkApp)=>act('app:'+app.id,
  ()=>post('/api/extensions/apps/'+encodeURIComponent(app.id)+'/state',{enabled:!app.enabled}),
  (app.enabled?en?'App disabled: ':'SDK 앱을 껐어요: ':(en?'App enabled: ':'SDK 앱을 켰어요: '))+app.manifest.name)
 const removeApp=(app:SdkApp)=>{
  if(app.enabled){setError(en?'Disable the app before unregistering it.':'등록을 해제하려면 먼저 앱을 비활성화해야 합니다.');return}
  if(!window.confirm((en?'Unregister this app? Prior runs are kept. ':'이 앱의 등록을 해제할까요? 기존 기록은 유지됩니다. ')+app.manifest.name))return
  void act('app:'+app.id,()=>del('/api/extensions/apps/'+encodeURIComponent(app.id)),(en?'App unregistered: ':'SDK 앱 등록을 해제했어요: ')+app.manifest.name)
 }
 const row=(key:string,title:string,meta:string,enabled:boolean,toggle:()=>void,remove?:()=>void,removeDisabled=false)=>
  <li key={key} className="flex flex-wrap items-center gap-2 border-t border-divider-soft py-2.5 first:border-t-0">
   <div className="min-w-0 flex-1">
    <strong className="block break-words text-ui-xs font-semibold text-ink-soft">{title}</strong>
    {meta&&<small className="mt-0.5 block break-all text-ui-micro text-muted">{meta}</small>}
   </div>
   <StateTag online={enabled}>{enabled?(en?'On':'켜짐'):(en?'Off':'꺼짐')}</StateTag>
   <Button size="sm" variant="secondary" disabled={Boolean(busy)} onClick={toggle} aria-label={(enabled?'끄기 ':'켜기 ')+title}>
    {busy===key?<LoaderCircle size={14} className="animate-spin"/>:<Power size={14}/>}
    {enabled?(en?'Turn off':'연결 해제'):(en?'Turn on':'켜기')}
   </Button>
   {remove&&<Button size="sm" variant="ghost" disabled={Boolean(busy)||removeDisabled} onClick={remove}
     className="text-rose-700" aria-label={(en?'Remove ':'삭제 ')+title}>
    <Trash2 size={14}/>{en?'Remove':'삭제'}
   </Button>}
  </li>
 const group=(label:string,count:number,children:ReactNode)=>
  count>0?<div className="grid gap-1"><h3 className="text-ui-tiny font-bold uppercase tracking-wider text-muted">{label} · {count}</h3><ul className="rounded-xl border border-divider bg-white px-3">{children}</ul></div>:null
 return <section aria-label={en?'Installed and registered':'설치·등록된 항목'} className="mb-5 rounded-2xl border border-divider bg-surface-soft p-4">
  <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
   <div>
    <h2 className="text-ui-base font-bold text-ink">{en?'Installed and registered':'설치·등록된 항목'}</h2>
    <p className="mt-1 text-ui-tiny leading-5 text-muted">
     {en?'Everything currently on this engine, with turn-off and remove in place. Search for a newer replacement in the marketplace tab.':'지금 이 엔진에 깔려 있는 것을 한 번에 봅니다. 더 나은 대안은 MCP 마켓에서 찾고, 여기서 바로 끄거나 지우면 됩니다.'}
    </p>
   </div>
   <Button size="sm" variant="secondary" disabled={Boolean(busy)} onClick={()=>void reload()}>
    {busy?<LoaderCircle size={14} className="animate-spin"/>:<RefreshCw size={14}/>}{en?'Refresh':'새로고침'}
   </Button>
  </div>
  <Notice message={error||skills.error||servers.error||host.error||apps.error}/>
  {notice&&<p role="status" className="mb-2 flex items-center gap-1.5 text-ui-tiny text-emerald-800"><Check size={14}/>{notice}</p>}
  {total===0?<p role="status" className="text-ui-xs text-muted">{en?'Nothing is installed yet. Use the marketplace tab to add a plugin, MCP server or skill.':'아직 설치된 항목이 없습니다. MCP 마켓에서 플러그인·MCP 서버·스킬을 추가하세요.'}</p>:
   <div className="grid gap-4">
    {group(en?'MCP servers':'MCP 서버',servers.value.length,servers.value.map(server=>
     row('mcp:'+server.id,server.name||server.id,
      [server.transport||'stdio',server.enabled===false?(en?'disconnected':'연결 해제됨'):(en?'connected':'연결됨'),server.url||server.command||''].filter(Boolean).join(' · '),
      server.enabled!==false,()=>void toggleServer(server),()=>removeServer(server))))}
    {group(en?'Plugins':'플러그인',installedPlugins.length,installedPlugins.map(plugin=>
     row('plugin:'+plugin.id,plugin.name||plugin.id,
      [plugin.version,plugin.state||''].filter(Boolean).join(' · '),
      plugin.enabled,()=>void togglePlugin(plugin),plugin.removable?()=>removePlugin(plugin):undefined,!plugin.removable)))}
    {group(en?'SDK apps':'SDK 앱',apps.value.length,apps.value.map(app=>
     row('app:'+app.id,app.manifest.name,
      [app.id,app.manifest.version].filter(Boolean).join(' · '),
      app.enabled,()=>void toggleApp(app),()=>removeApp(app),app.enabled)))}
    {group(en?'Skills':'스킬',skills.value.length,skills.value.map(skill=>
     row('skill:'+skill.id,skill.name||skill.id,
      [skill.source||'',skill.status||'',(skill.instructions||'').slice(0,70)].filter(Boolean).join(' · '),
      skill.enabled===true,()=>void toggleSkill(skill),()=>removeSkill(skill))))}
   </div>}
 </section>
}
