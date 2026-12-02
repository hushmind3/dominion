import {useCallback,useEffect,useState} from "react";
import {BookOpen,Check,History,Plus,RefreshCcw,Search,Trash2} from "lucide-react";
import {api,post} from "../api";

type Fact={
  id:string;text:string;importance:number;sourceSession:string|null;sourceEntry:string|null;
  version:number;createdAt:number;updatedAt:number;score?:number;
};
type Revision={version:number;text:string;savedAt:number};

export function MemoryPanel({session}:{session:string}){
  const [facts,setFacts]=useState<Fact[]>([]);
  const [query,setQuery]=useState("");
  const [draft,setDraft]=useState("");
  const [editId,setEditId]=useState<string|null>(null);
  const [importance,setImportance]=useState(1);
  const [busy,setBusy]=useState(false);
  const [problem,setProblem]=useState("");
  const [history,setHistory]=useState<{id:string;entries:Revision[]}|null>(null);
  const load=useCallback(async(q:string)=>{
    setBusy(true);setProblem("");
    try{
      const url="/api/memory"+(q.trim()?"?q="+encodeURIComponent(q.trim()):"");
      const result=await api<{facts:Fact[]}>(url);
      setFacts(result.facts);
    }catch(error){setProblem((error as Error).message);}
    finally{setBusy(false);}
  },[]);
  useEffect(()=>{void load("");},[load]);
  async function save(){
    const text=draft.trim();
    if(!text||busy)return;
    setBusy(true);setProblem("");
    try{
      if(editId){
        await api<Fact>("/api/memory/"+encodeURIComponent(editId),{
          method:"PATCH",headers:{"content-type":"application/json"},
          body:JSON.stringify({text,importance})
        });
      }else{
        await post("/api/memory",{text,importance,sourceSession:session});
      }
      setDraft("");setEditId(null);
      setHistory(null);
      const url="/api/memory"+(query.trim()?"?q="+encodeURIComponent(query.trim()):"");
      setFacts((await api<{facts:Fact[]}>(url)).facts);
    }catch(error){setProblem((error as Error).message);}
    finally{setBusy(false);}
  }
  async function erase(fact:Fact){
    if(busy||!window.confirm("선택한 기억과 수정 이력을 영구 삭제하시겠습니까?"))return;
    setBusy(true);setProblem("");
    try{
      await api("/api/memory/"+encodeURIComponent(fact.id),{method:"DELETE"});
      setFacts(old=>old.filter(item=>item.id!==fact.id));
      if(history?.id===fact.id)setHistory(null);
      if(editId===fact.id){setEditId(null);setDraft("");}
    }catch(error){setProblem((error as Error).message);}
    finally{setBusy(false);}
  }
  async function showHistory(id:string){
    try{
      const result=await api<{revisions:Revision[]}>("/api/memory/"+encodeURIComponent(id)+"/revisions");
      setHistory({id,entries:result.revisions});
    }catch(error){setProblem((error as Error).message);}
  }
  return <div className="inspector-content memory-panel">
    <h3><BookOpen size={16}/> 사용자 확인 기억</h3>
    <p>직접 저장한 사실만 세션을 넘어 검색하며, 관련 작업에 Pi가 참고하도록 전달됩니다. 자동으로 대화를 기억하지 않습니다.</p>
    <div className="memory-search">
      <Search size={15}/>
      <input aria-label="기억 검색" placeholder="키워드 검색" value={query}
        onChange={event=>setQuery(event.target.value)}
        onKeyDown={event=>{if(event.key==="Enter")void load(query);}}/>
      <button aria-label="기억 검색 실행" disabled={busy} onClick={()=>void load(query)}><RefreshCcw size={14}/></button>
    </div>
    <section className="memory-editor">
      <label>{editId?"기억 수정 (이전 버전 보존)":"새로 기억할 사실 직접 저장"}</label>
      <textarea aria-label="기억 사실 내용" rows={4} maxLength={2400} value={draft}
        placeholder="예: 현재 프로젝트 백엔드는 Node.js + Pi SDK 1.7.0입니다."
        onChange={event=>setDraft(event.target.value)}/>
      <div>
        <label htmlFor="memory-importance">중요도</label>
        <select id="memory-importance" value={importance} onChange={event=>setImportance(Number(event.target.value))}>
          <option value={0}>0 · 낮음</option><option value={1}>1 · 보통</option>
          <option value={2}>2 · 높음</option><option value={3}>3 · 핵심</option>
        </select>
        {editId&&<button type="button" onClick={()=>{setEditId(null);setDraft("");}}>수정 취소</button>}
        <button type="button" disabled={busy||!draft.trim()} onClick={()=>void save()}>
          {editId?<Check size={14}/>:<Plus size={14}/>} {editId?"수정 저장":"기억 저장"}
        </button>
      </div>
    </section>
    {problem&&<p role="alert" className="file-error">{problem}</p>}
    <div className="memory-list">
      <h3>저장된 사실 {facts.length}개</h3>
      {facts.map(fact=><article key={fact.id}>
        <p>{fact.text}</p>
        <small>중요도 {fact.importance} · 버전 {fact.version}{fact.sourceSession?" · "+fact.sourceSession:""}</small>
        <div className="memory-actions">
          <button onClick={()=>{setEditId(fact.id);setDraft(fact.text);setImportance(fact.importance);}} disabled={busy}>수정</button>
          <button onClick={()=>void showHistory(fact.id)} disabled={busy}><History size={12}/>이력</button>
          <button onClick={()=>void erase(fact)} disabled={busy}><Trash2 size={12}/>삭제</button>
        </div>
        {history?.id===fact.id&&<div className="memory-revisions">{history.entries.length?
          history.entries.map(entry=><p key={entry.version}>v{entry.version}: {entry.text}</p>):
          <p>이전 버전이 없습니다.</p>}
        </div>}
      </article>)}
      {!facts.length&&<p className="resource-note">{busy?"불러오는 중":"저장된 사실이 없습니다."}</p>}
    </div>
  </div>;
}
