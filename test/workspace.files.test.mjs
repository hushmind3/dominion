import test from "node:test";
import assert from "node:assert/strict";
import {mkdtemp,writeFile,symlink,rm,mkdir} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {listFiles,readWorkspaceFile} from "../src/workspace/files.mjs";

test("workspace file explorer previews bounded local text without exposing secrets",async()=>{
  const root=await mkdtemp(join(tmpdir(),"dominion-browser-"));
  const external=await mkdtemp(join(tmpdir(),"dominion-external-"));
  try{
    await mkdir(join(root,"src"));
    await writeFile(join(root,"src","hello.ts"),"export const hello = 42;\n");
    await writeFile(join(root,".env.production"),"SECRET_KEY=do-not-leak");
    await writeFile(join(external,"secret.txt"),"secret");
    await symlink(join(external,"secret.txt"),join(root,"outside-link"));
    const listing=await listFiles(root,".");
    assert.ok(listing.entries.some(x=>x.name==="src"&&x.kind==="directory"));
    assert.ok(!listing.entries.some(x=>x.name.startsWith(".env")));
    assert.ok(!listing.entries.some(x=>x.name==="outside-link"));
    const inside=await listFiles(root,"src");
    assert.equal(inside.entries[0].name,"hello.ts");
    const preview=await readWorkspaceFile(root,"src/hello.ts");
    assert.equal(preview.text,"export const hello = 42;\n");
    await assert.rejects(readWorkspaceFile(root,"../secret.txt"),/Forbidden/);
    await assert.rejects(readWorkspaceFile(root,".env.production"),/Forbidden/);
    await assert.rejects(readWorkspaceFile(root,"outside-link"),/leaves workspace/);
  }finally{
    await rm(root,{recursive:true,force:true});
    await rm(external,{recursive:true,force:true});
  }
});
