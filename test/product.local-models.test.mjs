import test from 'node:test'
import assert from 'node:assert/strict'
import {mkdtemp,writeFile,rm} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {repoName,ggufFiles,inspectGguf,localModelManager} from '../src/product/local-models.mjs'
test('HF repo and path validation, complete shards only',()=>{
 assert.equal(repoName('owner/model-GGUF'),'owner/model-GGUF')
 for(const s of ['../a','a/../../b','https://x/y','a/CON','a/x.'])assert.throws(()=>repoName(s))
 const files=ggufFiles([{rfilename:'a.gguf',size:9},{rfilename:'../b.gguf'},{rfilename:'mmproj.gguf'},{rfilename:'x-00001-of-00002.gguf',size:2},{rfilename:'x-00002-of-00002.gguf',size:3},{rfilename:'y-00001-of-00002.gguf'}])
 assert.deepEqual(files.map(x=>[x.name,x.size,x.files.length]),[['a.gguf',9,1],['x-00001-of-00002.gguf',5,2]])
})
test('import existing GGUF without copying or modifying it; persistent catalog; reject fake file',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-model-'))
 try{
  const path=join(dir,'한글 모델.gguf'),invalid=join(dir,'bad.gguf')
  await writeFile(path,'GGUFfixture');await writeFile(invalid,'not gguf')
  await assert.rejects(inspectGguf(invalid),/GGUF/)
  const manager=localModelManager(join(dir,'profile'),{})
  const item=await manager.importFile({path})
  assert.equal(item.size,11)
  assert.equal((await manager.state()).library.length,1)
  await manager.importFile({path})
  assert.equal((await manager.state()).library.length,1)
  await manager.close()
  const reopened=localModelManager(join(dir,'profile'),{})
  assert.equal((await reopened.state()).library[0].id,item.id)
  await reopened.close()
 }finally{await rm(dir,{recursive:true,force:true})}
})
