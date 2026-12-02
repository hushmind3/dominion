import {useCallback,useEffect,useState} from "react";
import {ChevronLeft,FileCode2,Folder,RefreshCcw} from "lucide-react";
import {api} from "../api";

type Entry={name:string;path:string;kind:"directory"|"file"|"other";size:number|null};
type Listing={path:string;parent:string|null;entries:Entry[];truncated:boolean};
type Preview={path:string;text:string;size:number};
const endpoint=(base:string,path:string)=>base+"?path="+encodeURIComponent(path);

export function WorkspaceFileBrowser(){
  const [cwd,setCwd]=useState(".");
  const [listing,setListing]=useState<Listing|null>(null);
  const [preview,setPreview]=useState<Preview|null>(null);
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState("");
  const load=useCallback(async(dir:string)=>{
    setBusy(true);setError("");setPreview(null);
    try{
      const data=await api<Listing>(endpoint("/api/workspace/list",dir));
      setListing(data);setCwd(data.path);
    }catch(e){setError((e as Error).message);}
    finally{setBusy(false);}
  },[]);
  useEffect(()=>{void load(".");},[load]);
  async function open(entry:Entry){
    if(entry.kind==="directory"){await load(entry.path);return;}
    if(entry.kind!=="file")return;
    setBusy(true);setError("");
    try{setPreview(await api<Preview>(endpoint("/api/workspace/read",entry.path)));}
    catch(e){setError((e as Error).message);}
    finally{setBusy(false);}
  }
  return <div className="inspector-content workspace-browser">
    <h3>WORKSPACE FILES</h3>
    <div className="file-actions">
      <button onClick={()=>void load(listing?.parent??".")} disabled={busy||!listing?.parent} title="상위 폴더" aria-label="상위 폴더"><ChevronLeft size={16}/></button>
      <code title={cwd}>{cwd}</code>
      <button onClick={()=>void load(cwd)} disabled={busy} title="다시 읽기" aria-label="다시 읽기"><RefreshCcw size={15}/></button>
    </div>
    {error&&<p className="file-error" role="alert">{error}</p>}
    <div className="file-entries">
      {listing?.entries.map(entry=><button key={entry.path} disabled={busy||entry.kind==="other"}
        className="file-entry" onClick={()=>void open(entry)}>
        {entry.kind==="directory"?<Folder size={17}/>:<FileCode2 size={17}/>}
        <span>{entry.name}</span>{entry.kind==="file"&&entry.size!=null&&<small>{Math.ceil(entry.size/1024)}K</small>}
      </button>)}
      {listing?.truncated&&<p className="resource-note">첫 400개 항목을 표시합니다.</p>}
      {listing?.entries.length===0&&<p className="resource-note">이 폴더에는 표시할 파일이 없습니다.</p>}
    </div>
    {preview&&<section className="file-preview"><div>
      <strong>{preview.path}</strong><button onClick={()=>setPreview(null)} aria-label="파일 미리보기 닫기">닫기</button>
    </div><pre>{preview.text}</pre></section>}
  </div>;
}
