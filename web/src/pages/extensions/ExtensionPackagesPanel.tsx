// Package storefront: receives all server state and effects from a replaceable controller.
import {PackagePlus,Package,Search,RefreshCw,Settings2,ChevronRight,Upload} from 'lucide-react'
import {Button,TextInput,SelectInput} from '../../components/Primitives'
import {Notice,Panel} from '../../components/UI'
import {usePackageStore} from './packages/usePackageStore'
import {RegistrySettingsDialog} from './packages/RegistrySettingsDialog'
import {PackageReviewDialog} from './packages/PackageReviewDialog'

export function ExtensionPackagesPanel(){
 const store=usePackageStore()
 const {tr,sources,installed,view,setView,query,setQuery,installedQuery,setInstalledQuery,filter,setFilter,runtime,setRuntime,results,searched,searching,setSearching,searchError,searchAbort,settings,detail,busy,error,notice,fileRef,byId,canSearch,search,openSettings,show,importFile,shownCatalog,shownInstalled,active,pill,busyIcon,card}=store
return <div className="grid min-w-0 gap-4" data-extension-store>
  <header className="flex flex-wrap items-start justify-between gap-3">
   <div><h2 className="flex items-center gap-2 text-lg font-semibold"><PackagePlus size={20}/>{tr('확장 프로그램','Extensions')}</h2><p className="mt-1 text-xs text-[#7C7469]">{tr('필요한 기능만 찾아 설치하고 관리하세요.','Discover and manage only the capabilities you need.')}</p></div>
   <div className="flex flex-wrap gap-2">
    <input ref={fileRef} type="file" accept=".json,.dominion" hidden onChange={e=>{const file=e.currentTarget.files?.[0];e.currentTarget.value='';if(file)void importFile(file)}}/>
    <Button disabled={Boolean(busy)} onClick={()=>fileRef.current?.click()}>{busy==='import'?busyIcon:<Upload size={15}/>} {tr('파일 설치','Install from file')}</Button>
    <Button disabled={Boolean(busy)||sources.loading} onClick={openSettings}><Settings2 size={15}/> {tr('검색 출처','Search sources')}</Button>
   </div>
  </header>
  <div className="flex flex-wrap items-center gap-2 border-b border-[#E7E0D5] pb-3" role="tablist" aria-label={tr('확장 관리','Extension management')}>
   <Button role="tab" aria-selected={view==='browse'} variant={view==='browse'?'primary':'ghost'} onClick={()=>setView('browse')}><Search size={15}/>{tr('탐색','Browse')}</Button>
   <Button role="tab" aria-selected={view==='installed'} variant={view==='installed'?'primary':'ghost'} onClick={()=>setView('installed')}><Package size={15}/>{tr('설치됨','Installed')} {installed.value.length}</Button>
   <span className="ml-auto text-xs text-[#7C7469]">{installed.loading?tr('불러오는 중','Loading'):active+' '+tr('개 활성','active')}</span>
  </div>
  {!detail&&!settings&&<Notice message={error||installed.error||sources.error}/>}
  {notice&&!detail&&<p role="status" className="text-xs text-emerald-800">{notice}</p>}
  {view==='browse'?<section className="grid min-w-0 gap-3" role="tabpanel" aria-label={tr('탐색','Browse')}>
   <form className="flex flex-wrap items-center gap-2" onSubmit={e=>{e.preventDefault();void search()}}>
    <TextInput className="flex-1 min-w-[140px]" aria-label={tr('확장 프로그램 검색','Search extensions')} value={query} maxLength={256} onChange={e=>setQuery(e.target.value)} placeholder={tr('이름 또는 필요한 기능 검색','Search by name or capability')}/>
    <Button type="submit" variant="primary" disabled={!canSearch}>{searching?busyIcon:<Search size={15}/>} {searching?tr('다시 검색','Search again'):tr('검색','Search')}</Button>
    {searching&&<Button onClick={()=>{searchAbort.current?.abort();setSearching(false)}}>{tr('검색 취소','Cancel search')}</Button>}
   </form>
   <div className="flex flex-wrap items-center gap-2 text-xs text-[#7C7469]">
    <span>{searched===null?tr('공개 확장 탐색','Discover published extensions'):tr('검색 결과','Results')+' '+shownCatalog.length+(searched?' · '+searched:'')}</span>
    <SelectInput className="ml-auto w-auto" aria-label={tr('실행 환경 필터','Runtime filter')} value={runtime} onChange={e=>setRuntime(e.target.value)}><option value="all">{tr('모든 실행 환경','All runtimes')}</option><option value="python">Python</option><option value="node">Node.js</option><option value="native">Native</option></SelectInput>
   </div>
   <Notice message={searchError}/>
   {!!results.errors.length&&<details className="rounded-xl border border-[#E7E0D5] p-3 text-xs"><summary className="cursor-pointer text-amber-800">{tr('일부 출처 조회 실패','Some sources failed')} · {results.errors.length}</summary>{results.errors.map((e,i)=><p key={i} className="mt-2 break-all">{e.source}: {e.error}</p>)}</details>}
   {searching&&<p role="status" className="flex items-center gap-2 text-xs text-[#7C7469]">{busyIcon}{tr('실제 레지스트리에서 확장을 찾고 있습니다.','Searching configured registries.')}</p>}
   {!searching&&searched===null&&!searchError&&<Panel className="grid justify-items-center gap-3 p-8 text-center"><PackagePlus size={32} className="text-[#8A8176]"/><strong>{tr('필요한 확장을 찾아보세요','Find an extension')}</strong><p className="text-xs text-[#7C7469]">{canSearch?tr('검색어를 입력하거나 공개 목록을 탐색하세요.','Search or browse the public catalog.'):tr('검색 출처를 설정하거나 파일에서 설치하세요.','Configure a search source or install from file.')}</p><Button variant="primary" onClick={()=>canSearch?void search(''):openSettings()}>{canSearch?tr('전체 확장 탐색','Browse all'):tr('검색 출처 설정','Configure sources')}</Button></Panel>}
   {searched!==null&&!searching&&!shownCatalog.length&&<Panel className="p-6 text-center text-sm text-[#7C7469]">{results.errors.length?tr('정상 응답 출처에서 결과를 찾지 못했습니다.','No matches from successful sources.'):tr('조건에 맞는 확장이 없습니다.','No matching extensions.')}</Panel>}
   <div className="grid gap-3 lg:grid-cols-2">{shownCatalog.map(entry=>{
    const existing=byId.get(entry.manifest.id),sameRevision=existing?.revision===entry.revision
    const blocked=existing&&existing.source!==entry.source
    return <div key={entry.source+':'+entry.revision}>{card(entry.manifest,entry.source,()=>show({kind:'catalog',entry}),<>
     {sameRevision?pill(Boolean(existing?.enabled)):null}
     <Button size="sm" disabled={Boolean(busy)} onClick={()=>show(sameRevision?{kind:'installed',id:entry.manifest.id}:{kind:'catalog',entry},sameRevision||blocked||!entry.compatible?null:'install')}>{sameRevision?tr('관리','Manage'):blocked?tr('출처 충돌','Source conflict'):!entry.compatible?tr('호환 정보','Compatibility'):existing?tr('버전 변경','Change version'):tr('설치','Install')}</Button>
    </>)}</div>
   })}</div>
  </section>:<section role="tabpanel" aria-label={tr('설치됨','Installed')} className="grid min-w-0 gap-3">
   <div className="flex flex-wrap gap-2"><TextInput className="flex-1 min-w-[140px]" aria-label={tr('설치된 확장 검색','Search installed extensions')} placeholder={tr('설치된 확장 검색','Search installed extensions')} value={installedQuery} onChange={e=>setInstalledQuery(e.target.value)}/><SelectInput className="w-auto" aria-label={tr('활성 상태 필터','Activation filter')} value={filter} onChange={e=>setFilter(e.target.value)}><option value="all">{tr('전체','All')}</option><option value="enabled">{tr('활성','Enabled')}</option><option value="disabled">{tr('비활성','Disabled')}</option></SelectInput><Button disabled={Boolean(busy)} onClick={()=>void installed.reload()} aria-label={tr('목록 새로고침','Refresh list')}><RefreshCw size={15}/></Button></div>
   {installed.loading?<p role="status" className="text-xs">{tr('설치 목록을 불러오는 중','Loading installed extensions')}</p>:!shownInstalled.length&&<Panel className="grid justify-items-center gap-2 p-8 text-center"><Package size={30} className="text-[#8A8176]"/><strong>{installed.value.length?tr('조건에 맞는 확장이 없습니다','No matching installed extensions'):tr('설치된 확장이 없습니다','No extensions installed')}</strong><Button onClick={()=>{setView('browse');setFilter('all');setInstalledQuery('')}}>{tr('확장 탐색','Browse extensions')}</Button></Panel>}
   <div className="grid gap-3 lg:grid-cols-2">{shownInstalled.map(row=><div key={row.id}>{card(row.manifest,row.source,()=>show({kind:'installed',id:row.id}),<>{pill(row.enabled)}<Button size="sm" onClick={()=>show({kind:'installed',id:row.id})}>{tr('관리','Manage')}<ChevronRight size={14}/></Button></>)}</div>)}</div>
  </section>}
  <RegistrySettingsDialog store={store}/>
  <PackageReviewDialog store={store}/>
 </div>
}
