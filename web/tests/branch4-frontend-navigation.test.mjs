// Branch-local navigation and Cloud wiring regression guards.
// Live click paths are covered by web/browser-tests/product.test.mjs.
import {test} from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {fileURLToPath} from 'node:url'

const root=fileURLToPath(new URL('../',import.meta.url))
const read=path=>readFileSync(root+path,'utf8')

test('every settings navigation item opens its own registered page',()=>{
 const shell=read('src/components/WorkspaceShell.tsx')
 assert.match(shell,/onClick=\{\(\) => onNavigate\(id\)\}/)
 assert.doesNotMatch(shell,/id === 'home' \? 'chat'/)
})

test('DOMINION Cloud mounts its own view with provider refresh',()=>{
 const models=read('src/pages/Models.tsx')
 assert.match(models,/\{id:'cloud',label:'DOMINION Cloud'\}/)
 assert.match(models,/\{tab==='cloud'&&<DominionCloudAccount initialTab="cloud" hideManagementNavigation onProviderAdded=\{providers\.reload\}\/>\}/)
})

test('branch4 Vite proxy and Rust engine use their own default port',()=>{
 assert.match(read('vite.config.ts'),/DOMINION_API_URL\|\|'http:\/\/127\.0\.0\.1:4323'/)
 assert.match(read('../src/config.rs'),/env_or\("DOMINION_PORT", "4323"\)\.parse\(\)\.unwrap_or\(4323\)/)
})

test('the Tauri desktop host, worker onboarding and SDK never default to another branch',()=>{
 const tauri=read('../src-tauri/src/engine.rs')
 const worker=read('../src/bin/dominion-worker.rs')
 const launcher=read('../scripts/install-launch-agent.sh')
 const ui=read('src/components/RemoteWorkPanel.tsx')
 const sdk=read('../packages/sdk-typescript/src/index.ts')
 const ko=read('src/i18n/ko.ts')
 const en=read('src/i18n/en.ts')
 assert.match(tauri,/unwrap_or\(4323\)/)
 assert.doesNotMatch(tauri,/http:\/\/127\.0\.0\.1:4317/)
 assert.match(worker,/http:\/\/127\.0\.0\.1:4323/)
 assert.match(launcher,/<string>4323<\/string>/)
 assert.match(ui,/DOMINION_WORKER_LOCAL_URL.*4323/)
 assert.equal((sdk.match(/http:\/\/127\.0\.0\.1:4323/g)||[]).length,2)
 assert.match(ko,/기본 주소는 127\.0\.0\.1:4323/)
 assert.match(en,/default address is 127\.0\.0\.1:4323/)
})

test('Cloud login has a keyboard-focused dialog and checkout is an inline region',()=>{
 const cloud=read('src/components/DominionCloudAccount.tsx')
 const login=read('src/components/cloud/CloudLoginDialog.tsx')
 assert.match(cloud,/showLoginOptions&&<CloudLoginDialog/)
 assert.match(login,/return <DialogBackdrop/)
 assert.match(login,/<DialogPanel aria-label="DOMINION 가입 및 로그인"/)
 assert.match(cloud,/showCheckout&&<section id="dominion-cloud-checkout" role="region"/)
 assert.doesNotMatch(cloud,/showLoginOptions&&<div role="dialog"/)
})

test('room configuration lives behind a typed reusable component with async provider adoption',()=>{
 const rooms=read('src/pages/Rooms.tsx')
 const config=read('src/components/rooms/RoomConfiguration.tsx')
 assert.match(rooms,/import \{RoomSettings\} from '\.\.\/components\/rooms\/RoomConfiguration'/)
 assert.match(config,/Providers are fetched asynchronously/)
 assert.match(config,/setProviderId\(available\[0\]\?\.id\|\|''\)/)
 assert.match(config,/aria-label=\{t\('rooms\.models'\)\}/)
})

test('responsive model, extension and plugin controls are reachable from a narrow viewport',()=>{
 const tabs=read('src/components/models/ModelHubTabs.tsx')
 const extensions=read('src/pages/Extensions.tsx')
 const pluginStyles=read('src/pages/extensions/plugin-workspace.css')
 assert.match(tabs,/overflow-x-auto/)
 assert.match(extensions,/overflow-x-auto/)
 assert.match(pluginStyles,/minmax\(min\(100%,230px\),1fr\)/)
 assert.match(pluginStyles,/width:min\(520px,calc\(100vw - 28px\)\)/)
})
