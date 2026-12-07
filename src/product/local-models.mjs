import {spawn,execFile} from 'node:child_process'
import {promisify} from 'node:util'
import {createHash,randomUUID} from 'node:crypto'
import {mkdir,readFile,writeFile,rename,realpath,stat,open,rm,access,readdir} from 'node:fs/promises'
import {createWriteStream} from 'node:fs'
import {join,resolve,basename,dirname,isAbsolute} from 'node:path'
import {homedir} from 'node:os'
import {Readable,Transform} from 'node:stream'
import {pipeline} from 'node:stream/promises'
import {setTimeout as delay} from 'node:timers/promises'
const exec=promisify(execFile)
const fail=(status,message)=>Object.assign(Error(message),{status})
const packages={llama:'ggml.llamacpp',ollama:'Ollama.Ollama',lmstudio:'ElementLabs.LMStudio'}
const servers={ollama:'http://127.0.0.1:11434/v1',lmstudio:'http://127.0.0.1:1234/v1',llama:'http://127.0.0.1:8080/v1',vllm:'http://127.0.0.1:8000/v1',litellm:'http://127.0.0.1:4000/v1'}
const host='https://huggingface.co'
const sha=s=>createHash('sha256').update(s).digest('hex')
const segment=s=>typeof s==='string'&&/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(s)&&!s.endsWith('.')&&!/^(con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i.test(s)
export function repoName(s){if(typeof s!=='string'||s.length>200||s.split('/').length!==2||!s.split('/').every(segment))throw fail(400,'올바른 Hugging Face 저장소 ID가 필요합니다.');return s}
export function ggufFiles(siblings){
 const files=(siblings||[]).filter(x=>typeof x.rfilename==='string'&&x.rfilename.length<512&&x.rfilename.split('/').every(segment)&&/\.gguf$/i.test(x.rfilename)&&!/mmproj|projector/i.test(basename(x.rfilename))).map(x=>({name:x.rfilename,size:Number(x.size??x.lfs?.size)||0,sha256:x.lfs?.sha256||null}))
 const result=[]
 for(const f of files){
  const m=f.name.match(/^(.*)-(\d{5})-of-(\d{5})\.gguf$/i)
  if(!m){result.push({name:f.name,files:[f],size:f.size});continue}
  if(m[2]!=='00001')continue
  const count=Number(m[3]);if(count<2||count>100)continue
  const parts=Array.from({length:count},(_,i)=>files.find(x=>x.name===m[1]+'-'+String(i+1).padStart(5,'0')+'-of-'+m[3]+'.gguf'))
  if(parts.every(Boolean))result.push({name:f.name,files:parts,size:parts.reduce((a,x)=>a+x.size,0)})
 }
 return result
}
export async function inspectGguf(file){
 if(typeof file!=='string'||!isAbsolute(file)||!/\.gguf$/i.test(file))throw fail(400,'절대 경로의 GGUF 파일을 선택하세요.')
 let path,info
 try{path=await realpath(file);info=await stat(path)}catch{throw fail(404,'모델 파일이 없습니다.')}
 if(!info.isFile())throw fail(400,'모델 파일이 아닙니다.')
 const handle=await open(path,'r')
 try{const buffer=Buffer.alloc(4);const {bytesRead}=await handle.read(buffer,0,4,0);if(bytesRead!==4||buffer.toString()!=='GGUF')throw fail(400,'GGUF 헤더가 올바르지 않습니다.')}finally{await handle.close()}
 return {path,name:basename(path),size:info.size,id:sha(path).slice(0,24)}
}
async function modelFile(file){
 const model=await inspectGguf(file)
 if(/mmproj|projector/i.test(model.name))throw fail(400,'프로젝터가 아닌 본체 GGUF를 선택하세요.')
 const m=model.name.match(/^(.*)-(\d{5})-of-(\d{5})\.gguf$/i)
 if(m){if(m[2]!=='00001'||Number(m[3])<2||Number(m[3])>100)throw fail(400,'분할 모델의 첫 번째 파일을 선택하세요.');for(let i=2;i<=Number(m[3]);i++){const p=await inspectGguf(join(dirname(model.path),m[1]+'-'+String(i).padStart(5,'0')+'-of-'+m[3]+'.gguf'));model.size+=p.size}}
 return model
}
async function jsonFetch(url,signal){const res=await fetch(url,{signal:signal||AbortSignal.timeout(15000),headers:{accept:'application/json'}});if(!res.ok)throw fail(502,'원격 API HTTP '+res.status);return res.json()}
async function findLlama(){
 const names=process.platform==='win32'?['llama-server.exe']:['llama-server']
 for(const name of names){
  const candidates=[...(process.env.PATH||'').split(process.platform==='win32'?';':':').filter(Boolean).map(p=>join(p.replace(/^"|"$/g,''),name))]
  if(process.env.LOCALAPPDATA)candidates.push(join(process.env.LOCALAPPDATA,'Microsoft','WinGet','Links',name))
  if(process.env.ProgramFiles)candidates.push(join(process.env.ProgramFiles,'WinGet','Links',name))
  for(const p of candidates){try{await access(p);if((await stat(p)).isFile())return p}catch{}}
 }
 return null
}
export function localModelManager(agentDir,pi){
 const root=join(agentDir,'local-models'),index=join(root,'library.json'),jobs=new Map()
 let serial=Promise.resolve(),configQueue=Promise.resolve(),runtime={status:'stopped'},child,closing=false
 const publicJobs=()=>[...jobs.values()].map(({controller,done,...j})=>j).reverse()
 const library=async()=>{try{const rows=JSON.parse(await readFile(index,'utf8'));if(!Array.isArray(rows))throw Error('invalid library');return rows}catch(e){if(e.code==='ENOENT')return [];throw fail(409,'로컬 모델 목록을 읽을 수 없습니다.')}}
 const remember=model=>{const task=serial.then(async()=>{const rows=await library();await mkdir(root,{recursive:true});const tmp=index+'.'+randomUUID()+'.tmp';try{await writeFile(tmp,JSON.stringify([...rows.filter(x=>x.id!==model.id),model],null,2),{flag:'wx'});await rename(tmp,index)}finally{await rm(tmp,{force:true}).catch(()=>{})}return model});serial=task.catch(()=>{});return task}
 const job=(kind,fn)=>{
  if(closing)throw fail(503,'로컬 관리자 종료 중')
  const j={id:randomUUID(),kind,status:'running',progress:0,total:0,message:'',controller:new AbortController()}
  jobs.set(j.id,j)
  j.done=Promise.resolve().then(()=>fn(j)).then(value=>{j.result=value;j.status='completed'},e=>{j.status=j.controller.signal.aborted?'cancelled':'failed';j.message=String(e.message||e).slice(-3000)})
  return {id:j.id}
 }
 const info=async repo=>{repo=repoName(repo);const data=await jsonFetch(host+'/api/models/'+repo+'?blobs=true');if(data.gated||data.private)throw fail(403,'로그인이 필요한 모델입니다. 공개 GGUF만 직접 다운로드할 수 있습니다.');if(!/^[a-f0-9]{40}$/i.test(data.sha||''))throw fail(502,'모델 리비전을 확인하지 못했습니다.');return {repo,revision:data.sha,options:ggufFiles(data.siblings)}}
 const search=async q=>{const p=new URLSearchParams({filter:'gguf',search:String(q||'').slice(0,150),sort:'downloads',direction:'-1',limit:'30'});const d=await jsonFetch(host+'/api/models?'+p);if(!Array.isArray(d))throw fail(502,'모델 목록 형식 오류');return d.map(x=>({id:x.id||x.modelId,downloads:x.downloads||0,gated:!!x.gated})).filter(x=>x.id)}
 const download=async b=>{
  const detail=await info(b.repo),choice=detail.options.find(x=>x.name===b.file)
  if(!choice||b.revision!==detail.revision)throw fail(409,'파일 또는 리비전이 변경되었습니다. 모델 정보를 새로고침하세요.')
  if(b.confirm!==true)throw fail(400,'다운로드 확인 필요')
  if(publicJobs().some(x=>x.kind==='download'&&x.status==='running'))throw fail(409,'다른 모델 다운로드 진행 중')
  let parent=join(root,'downloads');if(b.directory){if(typeof b.directory!=='string'||!isAbsolute(b.directory))throw fail(400,'절대 저장 경로가 필요합니다.');parent=await realpath(b.directory).catch(()=>{throw fail(404,'저장 폴더가 없습니다.')});if(!(await stat(parent)).isDirectory())throw fail(400,'저장 폴더를 선택하세요.')}else await mkdir(parent,{recursive:true});
  return job('download',async j=>{
   const dest=join(parent,'dominion-'+j.id);await mkdir(dest);j.total=choice.size
   try{
    for(const f of choice.files){
     j.message=f.name;const target=join(dest,...f.name.split('/'));await mkdir(dirname(target),{recursive:true})
     const url=host+'/'+detail.repo+'/resolve/'+detail.revision+'/'+f.name.split('/').map(encodeURIComponent).join('/')
     const res=await fetch(url,{signal:j.controller.signal})
     if(!res.ok||!res.body)throw fail(502,'파일 다운로드 HTTP '+res.status)
     const hash=createHash('sha256');let bytes=0
     await pipeline(Readable.fromWeb(res.body),new Transform({transform(chunk,_enc,cb){bytes+=chunk.length;j.progress+=chunk.length;hash.update(chunk);cb(null,chunk)}}),createWriteStream(target+'.part',{flags:'wx'}),{signal:j.controller.signal})
     const digest=hash.digest('hex')
     if(f.size&&bytes!==f.size||f.sha256&&digest!==f.sha256)throw fail(502,'다운로드 파일 무결성 검사 실패')
     await rename(target+'.part',target)
    }
    const entry=await modelFile(join(dest,...choice.name.split('/')))
    return await remember({...entry,repo:detail.repo,revision:detail.revision,source:'huggingface'})
   }catch(e){await rm(dest,{recursive:true,force:true}).catch(()=>{});throw e}
  })
 }
 const pick=async(b={})=>{
  if(process.platform!=='win32')throw fail(400,'Windows 파일 선택기입니다. 다른 OS는 경로를 직접 입력하세요.')
  try{const script=b.folder===true?"[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.FolderBrowserDialog; if($d.ShowDialog() -eq 'OK'){[Console]::WriteLine($d.SelectedPath)}":"[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.OpenFileDialog; $d.Filter='GGUF (*.gguf)|*.gguf'; $d.CheckFileExists=$true; if($d.ShowDialog() -eq 'OK'){[Console]::WriteLine($d.FileName)}";const {stdout}=await exec('powershell.exe',['-NoProfile','-STA','-Command',script],{timeout:300000,windowsHide:false});return {path:stdout.trim()}}catch(e){throw fail(502,'Windows 파일 선택기를 열지 못했습니다: '+e.message)}
 }
 const install=b=>{
  if(process.platform!=='win32'||!Object.hasOwn(packages,b.engine)||b.confirm!==true)throw fail(400,'Windows 실행기 및 설치 확인이 필요합니다.')
  if(publicJobs().some(x=>x.kind==='install'&&x.status==='running'))throw fail(409,'다른 설치 진행 중')
  return job('install',async j=>{
   const proc=spawn('winget.exe',['install','--id',packages[b.engine],'--exact','--source','winget','--accept-package-agreements','--accept-source-agreements'],{windowsHide:false,stdio:['ignore','pipe','pipe'],shell:false})
   proc.stdout.on('data',x=>{j.message=(j.message+x.toString()).slice(-3000)});proc.stderr.on('data',x=>{j.message=(j.message+x.toString()).slice(-3000)})
   await new Promise((ok,no)=>{proc.once('error',no);proc.once('exit',code=>code===0?ok():no(Error('WinGet 종료 코드 '+code+' '+j.message)))})
   return {engine:b.engine,exitCode:0,executable:b.engine==='llama'?await findLlama():null}
  })
 }
 const discover=async()=>Promise.all(Object.entries(servers).map(async([engine,baseUrl])=>{try{const r=await jsonFetch(baseUrl+'/models',AbortSignal.timeout(2000));return {engine,baseUrl,online:true,models:(Array.isArray(r.data)?r.data:[]).map(x=>x.id).filter(x=>typeof x==='string')}}catch{return {engine,baseUrl,online:false,models:[]}}}))
 const registerNow=async({provider,baseUrl,model,context,maxTokens,reasoning,managed=false})=>{
  const config=await pi.call('/api/models-config'),providers=config.providers||{}
  const existing=providers[provider]
  if(existing&&existing.baseUrl!==baseUrl)throw fail(409,'기존 Pi 제공자 주소가 다릅니다. 기존 설정을 보호하기 위해 중단했습니다.')
  const entry={id:model,name:model,input:['text'],reasoning:reasoning===true,contextWindow:context,maxTokens,cost:{input:0,output:0,cacheRead:0,cacheWrite:0}}
  await pi.call('/api/models-config',{...config,providers:{...providers,[provider]:{...existing,name:provider,baseUrl,api:'openai-completions',apiKey:existing?.apiKey||'local-no-billing',models:[...(managed?[]:(existing?.models||[]).filter(m=>m.id!==model)),entry]}}},'PUT')
  const cwd=await pi.cwd()
  for(let i=0;i<12;i++){const d=await pi.call('/api/models?cwd='+encodeURIComponent(cwd));if(d.modelList?.some(m=>m.provider===provider&&m.id===model))return {provider,model};await delay(500)}
  throw fail(502,'서버가 실행 중이지만 Pi 모델 목록 반영에 실패했습니다.')
 }
 const register=input=>{const task=configQueue.then(()=>registerNow(input));configQueue=task.catch(()=>{});return task}
 const settings=b=>{const context=Number(b.context??8192),maxTokens=Number(b.maxTokens??2048);if(!Number.isInteger(context)||context<1024||context>1048576||!Number.isInteger(maxTokens)||maxTokens<128||maxTokens>=context)throw fail(400,'컨텍스트와 최대 출력 토큰 범위를 확인하세요.');return {context,maxTokens,reasoning:b.reasoning===true}}
 const connect=async b=>{if(!Object.hasOwn(servers,b.engine))throw fail(400,'지원하지 않는 로컬 실행기');const baseUrl=servers[b.engine],d=await jsonFetch(baseUrl+'/models',AbortSignal.timeout(4000));if(!d.data?.some(x=>x.id===b.model))throw fail(409,'실행기가 반환한 모델 ID가 아닙니다.');return register({provider:'dominion-'+b.engine+'-local',baseUrl,model:b.model,...settings(b)})}
 const load=async b=>{
  if(b.confirm!==true)throw fail(400,'모델 실행 확인 필요')
  if(child||runtime.status==='starting')throw fail(409,'현재 모델을 중지한 후 실행하세요.')
  const item=(await library()).find(x=>x.id===b.id);if(!item)throw fail(404,'등록 모델 없음')
  const model=await modelFile(item.path),exe=await findLlama();if(!exe)throw fail(409,'llama-server가 없습니다. 먼저 실행기를 설치하세요. 설치 후 인식되지 않으면 DOMINION을 재시작하세요.')
  const opts=settings(b),gpu=Number(b.gpuLayers??99)
  if(!Number.isInteger(gpu)||gpu<0||gpu>999)throw fail(400,'GPU 레이어 범위 오류')
  const baseUrl='http://127.0.0.1:18081/v1',alias='local-'+model.id
  // Reserve the managed runtime state before admitting another launch.
  if(child||runtime.status==='starting')throw fail(409,'다른 모델이 시작 중입니다.')
  runtime={status:'starting',id:model.id,name:model.name,log:''}
  return job('runtime',async j=>{
   let proc
   try{
    // Never attach a model to a process we did not start.
    const net=await import('node:net')
    await new Promise((ok,no)=>{const s=net.createServer();s.once('error',()=>no(fail(409,'관리용 포트 18081이 이미 사용 중입니다.')));s.listen(18081,'127.0.0.1',()=>s.close(ok))})
    if(j.controller.signal.aborted)throw Error('실행 취소')
    proc=spawn(exe,['-m',model.path,'--host','127.0.0.1','--port','18081','--alias',alias,'-c',String(opts.context),'-ngl',String(gpu)],{shell:false,windowsHide:true,stdio:['ignore','pipe','pipe']});child=proc
    const append=x=>{runtime.log=(runtime.log+x.toString()).slice(-5000)}
    proc.stdout.on('data',append);proc.stderr.on('data',append)
    proc.once('error',e=>{append(e.message);runtime.status='failed'})
    proc.once('exit',code=>{if(child===proc){child=undefined;runtime.status=runtime.status==='stopping'?'stopped':'failed';if(code)runtime.log+=' exit '+code}})
    for(let i=0;i<600;i++){
     if(j.controller.signal.aborted||child!==proc||runtime.status!=='starting')throw Error('llama-server 종료 또는 시작 취소')
     try{
      const d=await jsonFetch(baseUrl+'/models',AbortSignal.timeout(1000))
      if(d.data?.some(x=>x.id===alias)){
       const selected=await register({provider:'dominion-managed-llama-runtime',baseUrl,model:alias,managed:true,...opts})
       if(child!==proc||runtime.status!=='starting')throw Error('모델 실행 취소')
       runtime={...runtime,status:'running',...selected};return selected
      }
     }catch(e){if(e.status===409||e.status===502&&String(e.message).includes('Pi 모델'))throw e}
     await delay(1000)
    }
    throw Error('모델 로딩 시간 초과')
   }catch(e){if(proc&&child===proc){runtime.status='stopping';proc.kill()}runtime.status=j.controller.signal.aborted?(child?'stopping':'stopped'):'failed';runtime.log=(runtime.log+' '+e.message).slice(-5000);throw e}
  })
 }
 const stop=()=>{for(const j of jobs.values())if(j.kind==='runtime'&&j.status==='running')j.controller.abort();if(child){runtime.status='stopping';child.kill()}else runtime.status='stopped';return runtime}
 return {
  async state(){return {platform:process.platform,engine:await findLlama(),directory:root,library:await library(),jobs:publicJobs(),runtime}},
  search,info,download,pick,install,discover,connect,load,stop,
  async importFile(b){return remember({...await modelFile(b.path),source:'disk'})},
  cancel(b){const j=jobs.get(b.id);if(!j||j.kind!=='download'||j.status!=='running')throw fail(409,'취소 가능한 다운로드가 없습니다.');j.controller.abort();return {cancelled:true}},
  async close(){closing=true;stop();for(const j of jobs.values())if(j.kind==='download')j.controller.abort();await Promise.allSettled([...jobs.values()].filter(j=>j.kind!=='install').map(j=>j.done))}
 }
}
