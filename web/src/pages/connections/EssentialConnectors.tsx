// Pinned essentials: the services people connect on day one, each card reading
// its real status from the route that owns it (OAuth, MCP servers, built-in tools).
import {useMemo,useState} from 'react'
import {
 Blocks,Check,ExternalLink,Github,Globe2,LoaderCircle,Mail,NotebookPen,RefreshCcw,
} from 'lucide-react'
import {Button} from '../../components/Primitives'
import {Panel,useRemote} from '../../components/UI'
import {openOAuth} from '../../api'
import {useLocale} from '../../i18n'

type Provider={id:string;name:string;configured:boolean;connected:boolean;account?:string|null}
type Account={provider:string;displayName:string;hasToken:boolean}
type McpServer={id:string;name?:string;enabled?:boolean;transport?:string;command?:string;args?:string[];url?:string}
type Tool={name:string}

type Card={
 id:string;name:string;blurb:string;
 icon:typeof Github;keywords?:RegExp;search?:string;builtin?:string;
}
const cards:Card[]=[
 {id:'github',name:'GitHub',blurb:'코드·이슈·PR을 읽고 쓰고, 저장소를 클론합니다.',icon:Github},
 {id:'google',name:'Google',blurb:'Gmail·드라이브·캘린더를 MCP 서버로 연결합니다.',icon:Mail,keywords:/google|gmail|workspace|drive|calendar/i,search:'google workspace'},
 {id:'notion',name:'Notion',blurb:'페이지·데이터베이스를 읽고 새 항목을 만듭니다.',icon:NotebookPen,keywords:/notion/i,search:'notion'},
 {id:'slack',name:'Slack',blurb:'채널 메시지와 스레드를 읽고 파일을 올립니다.',icon:Blocks,keywords:/slack/i,search:'slack'},
 {id:'browser',name:'브라우저',blurb:'내 Chrome으로 페이지를 열고 조작·로그인합니다.',icon:Globe2,builtin:'browser_control'},
]

function serverText(server:McpServer){
 return [server.name,server.command,server.url,(server.args||[]).join(' ')].filter(Boolean).join(' ').toLowerCase()
}

export function EssentialConnectors({onOpen}:{onOpen:(section:'quick-connect'|'market'|'capabilities',search?:string)=>void}){
 const english=useLocale()==='en'
 const providers=useRemote<Provider[]>('/api/oauth/providers',[])
 const accounts=useRemote<Account[]>('/api/oauth/connections',[])
 const servers=useRemote<McpServer[]>('/api/mcp',[])
 const tools=useRemote<Tool[]>('/api/tools',[])
 const [busy,setBusy]=useState('')
 const [error,setError]=useState('')
 const [notice,setNotice]=useState('')

 const status=useMemo(()=>cards.map(card=>{
  if(card.id==='github'){
   const account=accounts.value.find(item=>item.provider==='github'&&item.hasToken)
   const provider=providers.value.find(item=>item.id==='github')
   const connected=Boolean(account)||provider?.connected===true
   return {card,connected,detail:connected?(account?.displayName||provider?.account||(english?'GitHub account connected':'GitHub 계정 연결됨')):provider?.configured?(english?'App ready, account sign-in needed':'앱 자격 증명 준비됨·계정 연결 필요'):providers.loading?(english?'Checking':'확인 중'):(english?'Connect with the GitHub CLI':'GitHub CLI로 연결 가능')}
  }
  if(card.builtin){
   const available=tools.value.some(tool=>tool.name===card.builtin)
   return {card,connected:available,detail:available?(english?'Built in, no setup':'연결 없이 바로 사용'):tools.loading?(english?'Checking':'확인 중'):(english?'Built-in tool not found':'내장 도구를 찾지 못했습니다')}
  }
  const server=servers.value.find(item=>card.keywords?.test(serverText(item)))
  return {card,connected:Boolean(server),detail:server?(server.enabled===false?(english?'Registered, turned off':'등록됨·꺼져 있음'):(english?'MCP server registered':'MCP 서버 등록됨')):servers.loading?(english?'Checking':'확인 중'):(english?'Search and add':'검색해서 추가')}
 }),[accounts.value,providers.value,servers.value,servers.loading,tools.value,tools.loading,providers.loading])

 const reload=()=>{void providers.reload();void accounts.reload();void servers.reload();void tools.reload();setError('');setNotice('')}

 const act=async(card:Card)=>{
  setError('');setNotice('')
  if(card.id==='github'){
   const provider=providers.value.find(item=>item.id==='github')
   if(!provider?.configured&&!accounts.value.some(item=>item.provider==='github'&&item.hasToken)){onOpen('quick-connect');return}
   setBusy(card.id)
   try{await openOAuth('github');setNotice(english?'Finished in the GitHub window. This status refreshes automatically.':'GitHub 창에서 승인을 마치면 상태가 자동으로 갱신됩니다.')}
   catch(e){setError((e as Error).message)}
   finally{setBusy('')}
   return
  }
  if(card.builtin){onOpen('capabilities');return}
  onOpen('market',card.search)
 }

 return <section aria-label={english?'Essential connectors':'필수 연동'} className="mb-4">
  <div className="mb-2 flex flex-wrap items-end justify-between gap-2">
   <div className="min-w-0">
    <h2 className="m-0 text-ui-sm font-bold text-ink">{english?'Essential connectors':'필수 연동'}</h2>
    <p className="mt-1 text-ui-tiny leading-5 text-muted">{english?'The services you connect first. GitHub runs account sign-in; Google, Notion and Slack open the MCP marketplace search with the right query.':'먼저 연결하는 서비스입니다. GitHub은 계정 인증으로, Google·Notion·Slack은 MCP 마켓 검색어까지 채워서 이어집니다.'}</p>
   </div>
   <Button size="sm" variant="ghost" onClick={reload} aria-label={english?'Refresh connector status':'연동 상태 새로고침'}>
    <RefreshCcw size={14}/>{english?'Refresh':'상태 새로고침'}
   </Button>
  </div>
  <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 xl:grid-cols-5">
   {status.map(({card,connected,detail})=>{
    const Icon=card.icon
    return <Panel key={card.id} className="flex min-w-0 flex-col gap-2.5 rounded-xl p-3.5">
     <div className="flex items-start justify-between gap-2">
      <span className="grid size-9 shrink-0 place-items-center rounded-lg bg-brand-subtle text-brand"><Icon size={18}/></span>
      <span role="status" className={'inline-flex shrink-0 items-center gap-1.5 rounded-full border px-2 py-0.5 text-ui-micro font-semibold '+(connected?'border-emerald-200 bg-emerald-50 text-emerald-700':'border-divider bg-surface-warm text-muted-strong')}>
       <i className={'size-1.5 rounded-full '+(connected?'bg-emerald-500':'bg-stone-400')}/>{connected?(english?'Connected':'연결됨'):(english?'Not set up':'설정 필요')}
      </span>
     </div>
     <div className="min-w-0">
      <h3 className="m-0 text-ui-sm font-bold text-ink">{card.name}</h3>
      <p className="mt-1 line-clamp-2 text-ui-tiny leading-5 text-muted">{card.blurb}</p>
     </div>
     <div className="mt-auto flex flex-wrap items-center justify-between gap-1.5 border-t border-divider-soft pt-2.5">
      <span className="min-w-0 truncate text-ui-micro text-muted-strong" title={detail}>{detail}</span>
      <Button size="sm" variant={connected?'secondary':'primary'} disabled={busy===card.id} onClick={()=>void act(card)}
       aria-label={card.name+' '+(english?'open':'열기')}>
       {busy===card.id?<LoaderCircle size={13} className="animate-spin"/>:connected?<Check size={13}/>:<ExternalLink size={13}/>}
       {card.builtin?(english?'Open tools':'도구 확인'):connected?(english?'Manage':'관리'):card.id==='github'?(english?'Connect':'연결'):(english?'Find':'찾기')}
      </Button>
     </div>
    </Panel>
   })}
  </div>
  {error&&<p role="alert" className="mt-2 rounded-lg border border-rose-200 bg-rose-50 px-3 py-2 text-ui-xs text-rose-700">{error}</p>}
  {notice&&<p role="status" className="mt-2 rounded-lg border border-emerald-200 bg-emerald-50 px-3 py-2 text-ui-xs text-emerald-700">{notice}</p>}
 </section>
}
