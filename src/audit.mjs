import { createHash } from "node:crypto";
import { closeSync, fsyncSync, mkdirSync, openSync, writeSync } from "node:fs";
import { join } from "node:path";

// The one place SHA-256 is useful in the action flow: a concise fingerprint
// of the exact proposed tool arguments. No API key or file content is logged.
// The receipt is fsynced BEFORE an approved Pi native tool is allowed to run.
export function makeApprovalAudit(dataDir){
  const target=join(dataDir,"approval-receipts.jsonl");
  return function audit(item,allowed){
    mkdirSync(dataDir,{recursive:true,mode:0o700});
    const event={
      version:1,event:"pi.tool.approval",
      id:item.id,session:item.session,tool:item.tool,
      argumentsSha256:createHash("sha256").update(item.argumentsText).digest("hex"),
      decision:allowed?"allow":"deny",
      decidedAt:new Date().toISOString()
    };
    const bytes=Buffer.from(JSON.stringify(event)+"\n");
    const fd=openSync(target,"a",0o600);
    try{
      let off=0;
      while(off<bytes.length)off+=writeSync(fd,bytes,off,bytes.length-off);
      fsyncSync(fd);
    }finally{closeSync(fd);}
    return event;
  };
}
