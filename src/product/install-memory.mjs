import {createHash} from 'node:crypto'
import {mkdir,readFile,writeFile,mkdtemp,rename,rm,lstat} from 'node:fs/promises'
import {join} from 'node:path'
const directory=agentDir=>join(agentDir,'extensions','dominion-product-memory')
const files=async()=>({...Object.fromEntries(await Promise.all([['index.js','pi-memory-extension.mjs'],['memory.mjs','memory.mjs'],['hybrid-retrieval.mjs','hybrid-retrieval.mjs'],['auto-recall.mjs','auto-recall.mjs']].map(async([dest,source])=>[dest,await readFile(new URL(source,import.meta.url))]))), 'package.json':Buffer.from('{"type":"module","private":true}\n')})
const oldIndexSha='a6e4a2a957a2e8c7a722bdc14be0fbaa8b43e41f'
const blobHash=b=>createHash('sha1').update('blob '+b.length+'\\0').update(b).digest('hex')
async function readSafe(path){try{const st=await lstat(path);if(!st.isFile()||st.isSymbolicLink())return null;return readFile(path)}catch(e){if(e.code==='ENOENT')return null;throw e}}
export async function memoryExtensionStatus(agentDir){
 const dir=directory(agentDir),expected=await files()
 try{
  const st=await lstat(dir);if(!st.isDirectory()||st.isSymbolicLink())return {installed:false,conflict:true}
  const actual=await Promise.all(Object.entries(expected).map(async([name])=>[name,await readSafe(join(dir,name))]))
  const found=Object.fromEntries(actual)
  const same=Object.entries(expected).every(([name,bytes])=>found[name]?.equals(bytes))
  if(same)return {installed:true,conflict:false}
  // Only the exact previous DOMINION bundle may be upgraded by an explicit
  // install request. Modified user extensions and symlinks always conflict.
  const legacy=found['index.js']&&blobHash(found['index.js'])===oldIndexSha&&found['auto-recall.mjs']===null&&['memory.mjs','hybrid-retrieval.mjs','package.json'].every(name=>found[name]?.equals(expected[name]))
  return {installed:false,conflict:!legacy,...(legacy?{upgradable:true}:{})}
 }catch(e){if(e.code==='ENOENT'){try{await lstat(dir);return {installed:false,conflict:true}}catch(inner){if(inner.code==='ENOENT')return {installed:false,conflict:false};throw inner}}throw e}
}
export async function installMemoryExtension(agentDir){
 const state=await memoryExtensionStatus(agentDir);if(state.installed)return state
 if(state.conflict)throw Object.assign(Error('기존 확장 파일을 보존합니다. 수동 확인이 필요합니다.'),{status:409})
 if(state.upgradable){
  const dir=directory(agentDir),expected=await files(),stage=await mkdtemp(join(agentDir,'extensions','.dominion-memory-upgrade-'))
  try{
   for(const name of ['auto-recall.mjs','index.js'])await writeFile(join(stage,name),expected[name],{flag:'wx',mode:0o600})
   const current=await memoryExtensionStatus(agentDir)
   if(!current.upgradable)throw Object.assign(Error('확장 내용이 변경되었습니다. 사용자 파일을 보존합니다.'),{status:409})
   await rename(join(stage,'auto-recall.mjs'),join(dir,'auto-recall.mjs'))
   await rename(join(stage,'index.js'),join(dir,'index.js'))
   return memoryExtensionStatus(agentDir)
  }finally{await rm(stage,{recursive:true,force:true})}
 }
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
