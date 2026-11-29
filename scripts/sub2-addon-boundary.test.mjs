// Optional integrations must not become independent runtimes or add menus.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync,existsSync} from 'node:fs';

const source=path=>readFileSync(new URL('../'+path,import.meta.url),'utf8');
const core=source('src/api/mod.rs');
const extra=source('src/api/addons.rs');
const engine=source('src/engine/mod.rs');
const port=source('src/engine/addons/mod.rs');
const optionalPaths=[
 '/api/tools','/api/extensions/registries','/api/extensions/catalog','/api/extensions','/api/extensions/import','/api/extensions/:id','/api/extensions/:id/enable','/api/extensions/:id/status','/api/extensions/:id/versions','/api/browser/status','/api/browser/screenshot','/api/browser/action',
 '/api/gateways/freellmapi','/api/providers/:id/gateway',
 '/api/skills/:id/export','/api/mcp/presets','/api/mcp/catalog',
 '/api/mcp/discover','/api/skill-catalog','/api/skill-catalog/meta',
 '/api/skill-catalog/import','/api/skills/import-repo',
 '/api/oauth/providers','/api/oauth/connections','/api/oauth/providers/:id',
 '/api/oauth/:id/start','/api/oauth/:id/open','/api/oauth/:id/browser-open',
 '/api/oauth/:id/callback','/api/oauth/:id',
 '/api/channels/catalog','/api/channels','/api/channels/:id',
 '/api/channels/:id/diagnose','/api/webhooks/:id'
];
const routes=text=>[...text.matchAll(/\.route\(\s*["'](\/api\/[^"']+)["']/g)].map(x=>x[1]);

test('legacy and independent extension API paths stay outside the core router',()=>{
 const addonRoutes=routes(extra);
 // New optional product integrations are valid, provided they remain on the
 // shared authenticated host and do not slip into the core router.
 for(const p of optionalPaths)assert.ok(addonRoutes.includes(p),'missing addon route '+p);
 assert.equal(new Set(addonRoutes).size,addonRoutes.length,'duplicate addon route');
 for(const p of addonRoutes)assert.ok(!routes(core).includes(p),'core leaked '+p);
 assert.match(core,/router=router\.merge\(addons::routes\(\)\)/);
 assert.match(core,/middleware::from_fn_with_state\(state\.clone\(\), guard_writes\)/);
 assert.doesNotMatch(extra,/\.with_state\(|\.layer\(|TcpListener|fallback_service/);
});

test('all seven optional adapters are physically isolated and compatibility-exported',()=>{
 assert.match(engine,/pub mod addons;/);
 for(const name of ['browser','channel_adapter','discord','github_work','google_work','mcp','telegram']){
  assert.ok(existsSync(new URL('../src/engine/addons/'+name+'.rs',import.meta.url)),name);
  assert.ok(!existsSync(new URL('../src/engine/'+name+'.rs',import.meta.url)),'stale '+name);
  assert.ok(port.includes('pub mod '+name+';'),'unregistered '+name);
  assert.ok(!engine.includes('pub mod '+name+';'),'core module '+name);
 }
});

test('native model turn delegates all MCP tool operations through addon port',()=>{
 const turn=source('src/engine/services/conversation/chat/runtime/turn_body.rs');
 const dispatcher=source('src/engine/services/conversation/chat/runtime/tool_calls.rs');
 const discovery=source('src/engine/services/tools/chat_capability.rs');
 const catalog=source('src/engine/services/conversation/chat/runtime/tool_catalog.rs');
 assert.match(turn,/tool_catalog::prepare/);
 assert.match(catalog,/addons::tool_definitions/);
 assert.match(discovery,/addons::tool_definitions/);
 assert.match(dispatcher,/addons::requires_tool_approval/);
 assert.match(dispatcher,/addons::execute_tool/);
 assert.doesNotMatch(dispatcher,/mcp::(?:call|requires_approval)/);
 assert.match(port,/mcp::call/);
});

test('extension manager and SDK do not depend on MCP or model catalogs',()=>{
 const sdk=source('crates/dominion-agent-sdk/src/lib.rs');
 const sdkDeps=source('crates/dominion-agent-sdk/Cargo.toml');
 const manager=source('crates/dominion-extension-manager/Cargo.toml');
 const managerUi=source('web/src/pages/extensions/ExtensionPackagesPanel.tsx');
 const adapter=source('crates/dominion-mcp-adapter/Cargo.toml');
 assert.doesNotMatch(sdk,/pub mod mcp/);
 assert.doesNotMatch(sdkDeps+manager,/dominion-mcp-adapter|huggingface/);
 assert.match(sdkDeps,/dominion-turn-core/);
 assert.match(manager,/dominion-agent-sdk/);
 assert.match(adapter,/dominion-agent-sdk/);
 assert.doesNotMatch(managerUi,/\/api\/mcp|\/api\/model-library/);
 assert.match(managerUi,/\/api\/extensions\/catalog/);
 assert.match(managerUi,/\/api\/extensions\/registries/);
 assert.match(source('src/engine/services/conversation/chat/runtime/tool_calls.rs'),/extension_manager::execute/);
});
