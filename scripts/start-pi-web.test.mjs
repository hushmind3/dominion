import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {launchConfig,prepareProfile,npmInvocation,PI_WEB_VERSION} from './start-pi-web.mjs';
test('local-only pinned distribution, no desktop build',()=>{
 const config=launchConfig({PI_WEB_HOSTNAME:'0.0.0.0',DOMINION_PI_WEB_PORT:'30142',PI_WEB_NO_OPEN:'1',npm_execpath:'/npm-cli.js'},'/tmp/dominion');
 assert.equal(config.env.PI_WEB_HOSTNAME,'127.0.0.1');
 assert.equal(config.port,30142);
 assert.deepEqual(npmInvocation(config).args.slice(1),['exec','--yes','--package=@agegr/pi-web@'+PI_WEB_VERSION,'--','pi-web','--hostname','127.0.0.1','--port','30142','--no-open']);
 assert.throws(()=>launchConfig({DOMINION_PI_WEB_PORT:'0'}));
});
test('parallel default is 8 and existing agent settings are untouched',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'dominion-web-'));
 try{
  await prepareProfile(dir);
  const file=join(dir,'agents','settings.json');
  assert.deepEqual(JSON.parse(await readFile(file,'utf8')),{version:1,builtInEnabled:true,maxConcurrent:8});
  const authored='{"builtInEnabled":false,"maxConcurrent":12,"custom":"keep"}';
  await writeFile(file,authored);
  await prepareProfile(dir);
  assert.equal(await readFile(file,'utf8'),authored);
 }finally{await rm(dir,{recursive:true,force:true})}
});

test('fresh upstream profile is isolated and does not inject legacy memory',()=>{
 const config=launchConfig({},'/tmp/dominion');
 assert.equal(config.agentDir,join('/tmp/dominion','.data','pi-stock-agent'));
 assert.equal(Object.hasOwn(config.env,'DOMINION_MEMORY_DB'),false);
 const explicit=launchConfig({PI_CODING_AGENT_DIR:'/tmp/explicit-pi'});
 assert.equal(explicit.agentDir,join('/tmp','explicit-pi'));
});
