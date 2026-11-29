import {useState} from 'react'
import {Plus,X} from 'lucide-react'
import {post} from '../../../api'
import {Button} from '../../../components/Primitives'
import {Notice,useRemote} from '../../../components/UI'
import {useLocale} from '../../../i18n'
import {McpPluginSettings} from '../McpPluginSettings'
import {SdkExtensionsPanel} from '../SdkExtensionsPanel'

export function PluginAdministration({onChanged,onClose}:{onChanged:()=>void;onClose:()=>void}){
 const en=useLocale()==='en',host=useRemote<{installed:boolean;running:boolean;version:string}>('/api/plugins/host',{installed:false,running:false,version:''})
 const [mode,setMode]=useState<'menu'|'connection'|'app'>('menu'),[error,setError]=useState('')
 return <><div className="mb-5 flex items-center justify-between"><h2 className="text-lg font-semibold">{en?'Plugin administration':'플러그인 관리 설정'}</h2><Button variant="ghost" size="icon" aria-label={en?'Close plugin administration':'플러그인 관리 설정 닫기'} onClick={onClose}><X size={18}/></Button></div><Notice message={error||host.error}/>{mode==='menu'?<div className="grid gap-4"><p className="text-sm text-muted">{host.value.running?(en?'Plugin host is running':'플러그인 호스트 실행 중'):(en?'The plugin host starts automatically on installation.':'설치 버튼을 누르면 필요한 호스트가 자동으로 준비됩니다.')} {host.value.version}</p><Button variant="secondary" onClick={()=>setMode('connection')}><Plus size={16}/>{en?'Connect a custom plugin':'직접 플러그인 연결'}</Button><Button variant="secondary" onClick={()=>setMode('app')}>{en?'Register an SDK app':'SDK 앱 등록'}</Button>{!host.value.running&&<Button variant="ghost" onClick={()=>void post('/api/plugins/host/start',{}).then(()=>{void host.reload();onChanged()}).catch(e=>setError(e.message))}>{en?'Check plugin host':'플러그인 호스트 확인'}</Button>}{host.value.running&&<Button variant="ghost" onClick={()=>void post('/api/plugins/host/stop',{}).then(()=>{void host.reload();onChanged()}).catch(e=>setError(e.message))}>{en?'Stop plugin host':'플러그인 호스트 중지'}</Button>}</div>:mode==='connection'?<McpPluginSettings connection={{name:'',transport:'http',enabled:false}} onChanged={onChanged} onRemoved={onClose}/>:<SdkExtensionsPanel registrationOnly onRegistered={()=>{onChanged();onClose()}}/>}</>
}
