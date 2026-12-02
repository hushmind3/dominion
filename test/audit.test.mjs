import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createApprovalGate } from "../src/approval.mjs";
import { makeApprovalAudit } from "../src/audit.mjs";

test("Approved Pi mutation has an fsynced immutable argument fingerprint receipt",async()=>{
  const root=await mkdtemp(join(tmpdir(),"pi-approval-audit-"));
  try{
    const gate=createApprovalGate({sessionFor:()=>"general",onDecision:makeApprovalAudit(root)});
    const arguments_={path:"README.md",content:"exact bytes"};
    const requested=gate.request({name:"write",arguments:arguments_},{conversationId:"child-1"},{});
    const item=gate.list()[0];
    assert.equal(gate.decide(item.id,true),true);
    assert.equal(await requested,undefined);
    const [line]=String(await readFile(join(root,"approval-receipts.jsonl"),"utf8")).trim().split("\n");
    const receipt=JSON.parse(line);
    assert.equal(receipt.id,item.id);
    assert.equal(receipt.session,"general");
    assert.equal(receipt.decision,"allow");
    assert.equal(receipt.argumentsSha256,createHash("sha256").update(
      JSON.stringify(arguments_)).digest("hex"));
    assert.equal(JSON.stringify(receipt).includes("exact bytes"),false);
    gate.close();
  }finally{await rm(root,{force:true,recursive:true});}
});

test("An audit disk error blocks the original Pi ToolTask from running",async()=>{
  const root=await mkdtemp(join(tmpdir(),"pi-audit-deny-"));
  try{
    const badPath=join(root,"not-a-directory");
    await writeFile(badPath,"not directory");
    const gate=createApprovalGate({onDecision:makeApprovalAudit(badPath)});
    const response=gate.request({name:"bash",arguments:{command:"echo should-not-run"}},
      {conversationId:"pi-root"},{});
    const {id}=gate.list()[0];
    assert.throws(()=>gate.decide(id,true),/durable receipt unavailable/);
    assert.match((await response).block,/audit failed/);
    assert.equal(gate.list().length,0);
    gate.close();
  }finally{await rm(root,{force:true,recursive:true});}
});
