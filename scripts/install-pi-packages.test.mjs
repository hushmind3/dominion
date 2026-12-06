import test from 'node:test';
import assert from 'node:assert/strict';
import {installInvocation,PI_PACKAGES} from './install-pi-packages.mjs';
import {launchConfig,PI_VERSION} from './start-pi-web.mjs';
test('uses the same official Pi version and exact upstream Git revision',()=>{
 const config=launchConfig({npm_execpath:'/npm-cli.js',PI_CODING_AGENT_DIR:'/tmp/pi-profile'});
 const source=PI_PACKAGES[0];
 assert.match(source,/^git:github\.com\/linellazatin\/openpi-memory@[a-f0-9]{40}$/);
 assert.deepEqual(installInvocation(config,source).args,['/npm-cli.js','exec','--yes','--package=@earendil-works/pi-coding-agent@'+PI_VERSION,'--','pi','install',source]);
 assert.throws(()=>installInvocation(config,'git:unreviewed'),/Unknown/);
});
