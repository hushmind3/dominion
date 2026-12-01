import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..');
const file=p=>readFileSync(path.join(root,p),'utf8');
test('installed Tauri app packages the exact Pi engine and private Node interpreter',()=>{
 const bundle=JSON.parse(file('src-tauri/tauri.conf.json')).bundle;
 assert.equal(bundle.resources['resources/pi-node/'],'pi-node/');
 assert.equal(bundle.resources['resources/pi-bridge/'],'pi-bridge/');
 const script=file('scripts/prepare-desktop.mjs');
 for(const term of ['process.execPath','pi-bridge','node_modules','runner.mjs',
   'pi-node','copyFileSync','cpSync','throw Error'])assert.ok(script.includes(term),term);
 const runtime=file('src-tauri/src/engine.rs');
 for(const term of ['DOMINION_PI_NODE','DOMINION_PI_BRIDGE','pi_sdk.is_dir()',
   'Bundled Pi SDK/Node runtime is missing'])assert.ok(runtime.includes(term),term);
 const manifest=JSON.parse(file('pi-bridge/package.json'));
 assert.equal(manifest.dependencies['@earendil-works/pi-coding-agent'],'1.7.0');
 assert.match(file('.github/workflows/release.yml'),/npm install --prefix pi-bridge/);
});
