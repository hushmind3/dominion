import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,rm,readFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {spawnSync} from 'node:child_process';
import {packagePortable} from '../scripts/package-portable.mjs';
test('PC bundle contains official Pi+DOMINION code and excludes secrets/build caches',async()=>{
 const out=await mkdtemp(join(tmpdir(),'dominion-portable-test-'));
 try{
  const result=await packagePortable(out);
  assert.ok(result.files>100);
  const tar=spawnSync('tar',['-tzf',result.archive],{encoding:'utf8'});
  assert.equal(tar.status,0,tar.stderr);
  const paths=tar.stdout.split(/\r?\n/).map(path=>path.replaceAll('\\','/').replace(/\/\.\//g,'/').trim()).filter(Boolean);
  for(const needed of ['DOMINION/package.json','DOMINION/scripts/start-dominion-pi-web.mjs','DOMINION/src/product/work.mjs','DOMINION/web/src/pi-web.ts','DOMINION/start-dominion.cmd','DOMINION/start-dominion.command','DOMINION/SHA256-MANIFEST.json'])assert.ok(paths.includes(needed),needed+' not found in archive. First entries: '+JSON.stringify(paths.slice(0,15)));
  assert.ok(!paths.some(p=>/\/(?:node_modules|\.data|\.git|artifacts|dist|auth\.json)(?:\/|$)/.test(p)));
  assert.ok(!paths.some(p=>/\.(?:sqlite|pem|p12)$/.test(p)));
  const manifest=spawnSync('tar',['-xOf',result.archive,'DOMINION/SHA256-MANIFEST.json'],{encoding:'utf8'});
  const m=JSON.parse(manifest.stdout);
  assert.equal(m.files.length,result.files);
  assert.ok(m.files.every(x=>/^[a-f0-9]{64}$/.test(x.sha256)));
 }finally{await rm(out,{recursive:true,force:true})}
});
