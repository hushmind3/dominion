import { RefreshCw } from 'lucide-react'
import { Button } from '../../components/Primitives'
import { t } from '../../i18n'

import { useModelHub } from '../../hooks/useModelHub'


type Props={hub:ReturnType<typeof useModelHub>}
export function FreeModelsPanel({hub}:Props){
 const {providers,counts,error,tab,freeCatalog,freeBusy,refreshFreeCatalog}=hub
 return <>{tab==='free'&&<section className="mb-4 flex flex-wrap items-center gap-2 rounded-xl border border-[#E7E0D5] bg-[#FFFDF9] px-3 py-2 text-[11px] text-[#7C7469]" title={t('models.freeCheck.note')}>
   <strong className="text-[#3A342D]">{t('models.freeCheck.title')}</strong>
   <span className="rounded bg-emerald-50 px-1.5 py-0.5 font-semibold text-emerald-700">{freeCatalog.loading||freeCatalog.error?'—':t('models.freeCheck.free',{count:freeCatalog.value.counts?.free||0})}</span>
   <span className="rounded bg-[#F1ECE3] px-1.5 py-0.5 font-semibold text-[#8A8176]">{freeCatalog.loading||freeCatalog.error?'—':t('models.freeCheck.unknown',{count:freeCatalog.value.counts?.unknown||0})}</span>
   <span className="rounded bg-[#F7EEE9] px-1.5 py-0.5 font-semibold text-[#A05B48]">{freeCatalog.loading||freeCatalog.error?'—':t('models.freeCheck.paid',{count:freeCatalog.value.counts?.paid||0})}</span>
   {!freeCatalog.error&&freeCatalog.value.providers.filter(p=>!p.reachable).length>0&&<span className="font-semibold text-rose-600">{t('models.freeCheck.failed',{count:freeCatalog.value.providers.filter(p=>!p.reachable).length})}</span>}
   <span className="ml-auto text-[10px] text-[#9C9388]">{freeCatalog.loading?t('models.freeCheck.loading'):freeCatalog.error?t('models.freeCheck.unavailable'):freeCatalog.value.updatedAt?t('models.freeCheck.updated',{time:new Date(freeCatalog.value.updatedAt).toLocaleString()}):t('models.freeCheck.empty')}</span>
   <Button type="button" variant="ghost" size="sm" disabled={freeBusy} onClick={()=>void refreshFreeCatalog()}>{freeBusy?<RefreshCw size={13} className="animate-spin"/>:<RefreshCw size={13}/>} {freeBusy?t('models.freeCheck.checking'):t('models.freeCheck.refresh')}</Button>
  </section>}
{tab==='free'&&<section className="mb-4 rounded-2xl border border-[#E7E0D5] bg-[#FFFDF9] p-4">
   <h2 className="mb-2 text-[14px] font-semibold text-[#3A342D]">업체별 무료 모델 조회</h2>
   <p className="mb-3 text-[12px] text-[#7C7469]">무료 여부는 제공 업체의 조회 결과를 기준으로 표시합니다. 실제 사용은 해당 업체 연결 상태에 따라 달라집니다.</p>
   {freeCatalog.loading?<p className="text-[12px] text-[#8A8176]">{t('models.freeCheck.loading')}</p>:freeCatalog.error?<p role="status" className="text-[12px] text-[#8A8176]">{t('models.freeCheck.unavailable')}</p>:freeCatalog.value.providers.length===0?<p className="text-[12px] text-[#8A8176]">{t('models.freeCheck.noResults')}</p>:<div className="grid gap-2 sm:grid-cols-2">{freeCatalog.value.providers.map(provider=><div key={provider.providerId} className="rounded-xl border border-[#EFE9DF] bg-[#FAF7F1] p-3"><div className="flex items-center justify-between gap-2"><strong className="text-[12px] text-[#3A342D]">{provider.providerName}</strong><span className={'text-[10px] '+(provider.reachable?'text-emerald-700':'text-rose-600')}>{provider.reachable?'조회됨':'연결 실패'}</span></div>{provider.error&&<p className="mt-1 text-[11px] text-rose-600">{provider.error}</p>}<div className="mt-2 max-h-40 space-y-1 overflow-auto">{provider.models.filter(model=>model.free===true).map(model=><p key={model.id} className="break-all text-[11px] text-[#6F675D]">{model.id}</p>)}{!provider.models.some(model=>model.free===true)&&<p className="text-[11px] text-[#8A8176]">무료로 분류된 모델 없음</p>}</div></div>)}</div>}
  </section>} </>
}
