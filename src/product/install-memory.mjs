import {mkdir,readFile,writeFile,mkdtemp,rename,rm,lstat} from 'node:fs/promises'
import {join} from 'node:path'
const directory=agentDir=>join(agentDir,'extensions','dominion-product-memory')
const files=async()=>({...Object.fromEntries(await Promise.all([['index.js','pi-memory-extension.mjs'],['memory.mjs','memory.mjs'],['hybrid-retrieval.mjs','hybrid-retrieval.mjs']].map(async([dest,source])=>[dest,await readFile(new URL(source,import.meta.url))]))), 'package.json':Buffer.from('{"type":"module","private":true}\n')})
export async function memoryExtensionStatus(agentDir){
 const dir=directory(agentDir),expected=await files()
 try{
  const st=await lstat(dir);if(!st.isDirectory()||st.isSymbolicLink())return {installed:false,conflict:true}
  const same=await Promise.all(Object.entries(expected).map(async([name,bytes])=>{const path=join(dir,name);const st=await lstat(path);return st.isFile()&&!st.isSymbolicLink()&&(await readFile(path)).equals(bytes)}))
  return {installed:same.every(Boolean),conflict:!same.every(Boolean)}
 }catch(e){if(e.code==='ENOENT'){try{await lstat(dir);return {installed:false,conflict:true}}catch(inner){if(inner.code==='ENOENT')return {installed:false,conflict:false};throw inner}}throw e}
}
export async function installMemoryExtension(agentDir){
 const state=await memoryExtensionStatus(agentDir);if(state.installed)return state
 if(state.conflict)throw Object.assign(Error('기존 확장 파일을 보존합니다. 수동 확인이 필요합니다.'),{status:409})
 const extensions=join(agentDir,'extensions');await mkdir(extensions,{recursive:true,mode:0o700})
 const stage=await mkdtemp(join(extensions,'.dominion-memory-stage-'))
 try{
  for(const [name,bytes] of Object.entries(await files()))await writeFile(join(stage,name),bytes,{flag:'wx',mode:0o600})
  // Never overwrite a user extension. An existing nonempty directory refuses rename.
  const latest=await memoryExtensionStatus(agentDir);if(latest.installed)return latest;if(latest.conflict)throw Object.assign(Error('Existing extension'),{status:409})
  await rename(stage,directory(agentDir))
  return await memoryExtensionStatus(agentDir)
 }finally{await rm(stage,{recursive:true,force:true})}
}
