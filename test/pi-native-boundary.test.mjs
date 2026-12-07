import test from 'node:test';
import assert from 'node:assert/strict';
import {existsSync,readFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {join} from 'node:path';
const root=fileURLToPath(new URL('../',import.meta.url));
const read=p=>readFileSync(join(root,p),'utf8');
const rootPkg=JSON.parse(read('package.json'));
const webPkg=JSON.parse(read('web/package.json'));
test('DOMINION PC default, desktop alias and native UI use stock Pi only',()=>{
 assert.match(rootPkg.scripts.start,/start-dominion-pi-web/);
 assert.match(rootPkg.scripts['start:desktop'],/scripts\/start-desktop\.mjs/);
 assert.match(read('scripts/start-desktop.mjs'),/start-dominion-pi-web\.mjs/);
 assert.match(rootPkg.scripts['start:native-ui'],/start:pi-web/);
 assert.equal(rootPkg.dependencies['@earendil-works/pi-coding-agent'],'1.8.0');
 for(const [key,value] of Object.entries(rootPkg.scripts))assert.doesNotMatch(value,/\bcargo\b|\brustc\b|vendor\/pi-desktop|\btauri\b/i,key);
});
test('obsolete PI-Desktop/Rust distribution and import CI cannot silently return',()=>{
 for(const path of ['vendor/pi-desktop','vendor/pi-session-orchestrator','.github/workflows/import-pi-desktop.yml','scripts/pi-desktop-adapter.test.mjs','scripts/verify-pi-parallel.mjs','scripts/migrate-rust-product.mjs','src/product/migrate-rust.mjs'])assert.equal(existsSync(join(root,path)),false,path);
 assert.equal(webPkg.devDependencies['@tauri-apps/cli'],undefined);
 assert.doesNotMatch(read('.github/workflows/pi-desktop-integration.yml'),/cargo|rust-toolchain|vendor\/pi-desktop/i);
});
test('shipped DOMINION React UI delegates model calls and sessions to Pi Web',()=>{
 assert.match(read('web/src/api.ts'),/piWebFetch,piWebStream/);
 assert.match(read('web/src/pi-web.ts'),/piWebEnabled=true/);
 assert.match(read('scripts/start-dominion-pi-web.mjs'),/start-pi-web\.mjs/);
});
