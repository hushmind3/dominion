import {X} from 'lucide-react'
import {Button,TextArea} from '../../../components/Primitives'
import {Notice} from '../../../components/UI'
import {DialogBackdrop,DialogPanel,DialogHeader,DialogBody,DialogActions} from '../../../components/Dialog'
import type {usePackageStore} from './usePackageStore'
type Store=ReturnType<typeof usePackageStore>

export function RegistrySettingsDialog({store}:{store:Store}){
 const {settings,setSettings,busy,tr,error,githubDiscovery,setGithubDiscovery,sourceText,setSourceText,save,busyIcon,running}=store
 return <>
{settings&&<DialogBackdrop onDismiss={()=>{if(!running.current)setSettings(false)}}><DialogPanel aria-label={tr('검색 출처 설정','Search source settings')}>
   <DialogHeader><h2 className="font-semibold">{tr('검색 출처 설정','Search source settings')}</h2><Button size="icon" disabled={Boolean(busy)} onClick={()=>setSettings(false)} aria-label={tr('닫기','Close')}><X size={18}/></Button></DialogHeader>
   <DialogBody><Notice message={error}/><label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={githubDiscovery} onChange={e=>setGithubDiscovery(e.target.checked)}/>{tr('GitHub 공개 확장 검색','Public GitHub discovery')}</label><p className="text-xs text-[#7C7469]">{tr('선택 기능입니다. 도미니온 자체 확장 규격을 사용합니다.','Optional discovery provider; packages use the DOMINION contract.')}</p><label className="grid gap-2 text-sm">{tr('독립 레지스트리 주소','Independent registry URLs')}<TextArea rows={4} value={sourceText} onChange={e=>setSourceText(e.target.value)} placeholder="https://example.com/catalog.json"/></label><p className="text-xs text-[#7C7469]">{tr('신뢰하는 HTTPS 주소를 한 줄씩 입력하세요. 최대 5개입니다.','One trusted HTTPS URL per line, maximum 5.')}</p></DialogBody>
   <DialogActions><Button disabled={Boolean(busy)} onClick={()=>setSettings(false)}>{tr('취소','Cancel')}</Button><Button variant="primary" disabled={Boolean(busy)} onClick={()=>void save()}>{busy==='sources'?busyIcon:null}{tr('저장','Save')}</Button></DialogActions>
  </DialogPanel></DialogBackdrop>}
 </>
}
