import test from "node:test";
import assert from "node:assert/strict";
import {mkdtemp,mkdir,writeFile,rm} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {createHash} from "node:crypto";
import {verifyArtifacts} from "../src/workspace/verify.mjs";

test("real file acceptance checks measure bytes/content/JSON, not Pi claims",async()=>{
  const folder=await mkdtemp(join(tmpdir(),"dominion-acceptance-"));
  try{
    await mkdir(join(folder,"out"));
    const bytes=Buffer.from([0,12,255,8]);
    await writeFile(join(folder,"out","binary.dat"),bytes);
    await writeFile(join(folder,"out","value.json"),JSON.stringify({passed:true,value:42}));
    const result=await verifyArtifacts(folder,[
      {kind:"fileExists",path:"out/binary.dat"},
      {kind:"fileSha256",path:"out/binary.dat",equals:createHash("sha256").update(bytes).digest("hex")},
      {kind:"jsonFieldEquals",path:"out/value.json",field:"passed",equals:true},
      {kind:"fileContains",path:"out/value.json",contains:'"value":42'},
      {kind:"fileAbsent",path:"out/never.txt"}
    ]);
    assert.equal(result.passed,true);
    assert.equal(result.checks.length,5);
    const falseClaim=await verifyArtifacts(folder,[{kind:"fileContains",path:"out/value.json",contains:"incorrect"}]);
    assert.equal(falseClaim.passed,false);
    const hidden=await verifyArtifacts(folder,[{kind:"fileAbsent",path:".env.production"}]);
    assert.equal(hidden.passed,false,"secret path should not pass merely because blocked");
    await assert.rejects(verifyArtifacts(folder,[]),/1 to 16/);
  }finally{await rm(folder,{recursive:true,force:true})}
});
