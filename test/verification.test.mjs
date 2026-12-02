import test from "node:test";
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {verifyChecks,validateChecks} from "../src/verification.mjs";
import {mkdtemp,mkdir,writeFile,rm,symlink} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";

test("Pi task success requires actual file evidence, not a model success message",async()=>{
  const root=await mkdtemp(join(tmpdir(),"pi-verification-"));
  try{
    await mkdir(join(root,"safe"));
    await writeFile(join(root,"safe","out.txt"),"verified output\n");
    const digest=createHash("sha256").update("verified output\n").digest("hex");
    const result=await verifyChecks(root,[
      {kind:"fileExists",path:"safe/out.txt"},
      {kind:"fileContains",path:"safe/out.txt",contains:"verified output"},
      {kind:"fileSha256",path:"safe/out.txt",contains:digest},
      {kind:"fileAbsent",path:"missing.txt"}
    ]);
    assert.equal(result.verified,true);
    assert.equal(result.checks.length,4);
    assert.equal((await verifyChecks(root,[{kind:"fileExists",path:"missing.txt"}])).verified,false);
    assert.equal((await verifyChecks(root,[{kind:"fileContains",path:"safe/out.txt",contains:"MODEL_LIED"}])).verified,false);
    assert.equal((await verifyChecks(root,[{kind:"fileExists",path:"../outside"}])).verified,false);
    await symlink("/etc",join(root,"link"));
    assert.equal((await verifyChecks(root,[{kind:"fileExists",path:"link/passwd"}])).verified,false);
  }finally{
    await rm(root,{recursive:true,force:true});
  }
});
test("Artifact verification rejects unsafe and unbounded input",()=>{
  assert.deepEqual(validateChecks(undefined),[]);
  assert.throws(()=>validateChecks("file"),/array/);
  assert.throws(()=>validateChecks(Array(9).fill({kind:"fileExists",path:"x"})),/at most 8/);
  assert.throws(()=>validateChecks([{kind:"fileContains",path:"/etc/passwd",contains:"root"}]),/relative/);
  assert.throws(()=>validateChecks([{kind:"fileSha256",path:"a",contains:"bad"}]),/hash/);
});
