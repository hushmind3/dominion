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

test('Cloud login has a keyboard-focused dialog and checkout is an inline region',()=>{
 const cloud=read('src/components/DominionCloudAccount.tsx')
 assert.match(cloud,/showLoginOptions&&<DialogBackdrop/)
 assert.match(cloud,/<DialogPanel aria-label="DOMINION 가입 및 로그인"/)
 assert.match(cloud,/showCheckout&&<section id="dominion-cloud-checkout" role="region"/)
 assert.doesNotMatch(cloud,/showLoginOptions&&<div role="dialog"/)
})
