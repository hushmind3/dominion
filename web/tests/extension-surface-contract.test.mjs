import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';

const read=path=>readFileSync(new URL('../../'+path,import.meta.url),'utf8');

test('SDK extension registry is reachable from the product navigation',()=>{
 const extensions=read('web/src/pages/Extensions.tsx');
 const connections=read('web/src/pages/Connections.tsx');
 assert.match(extensions,/import \{ExtensionPackagesPanel\}/);
 assert.match(extensions,/<ExtensionPackagesPanel\s*\/>/);
 assert.match(extensions,/section==='plugins'\|\|section==='packages'/);
 assert.match(extensions,/embedded\?sectionSurface\(section\):tab/);
 assert.match(extensions,/key=\{embedded\?\(section\|\|'market'\):'standalone'\}/);
 assert.match(extensions,/mcpServersOnly=\{embedded&&section==='installed'\}/);
 const catalog=read('web/src/pages/extensions/PluginCatalog.tsx');
 assert.match(catalog,/mcpServersOnly\?catalog\.items\.filter\(item=>Boolean\(item\.connection\)\)/);
 assert.match(extensions,/if\(embedded\)return <div className="dominion-plugin-workspace/);
 assert.match(connections,/<ExtensionsPage section=\{section\} embedded\s*\/>/);
 assert.match(connections,/id:'plugins',label:/);
});

test('common input controls inherit Tailwind 4 design tokens',()=>{
 const theme=read('web/src/theme.css');
 const primitives=read('web/src/components/Primitives.tsx');
 assert.match(theme,/@import "tailwindcss";/);
 for(const name of ['brand','surface','ink','border-field','ink-placeholder','surface-hover']){
  assert.ok(theme.includes('--color-'+name+':'),'missing design token '+name);
 }
 assert.doesNotMatch(primitives,/\[#[0-9a-f]{6}\]/i);
 assert.match(primitives,/focus-visible:ring-brand/);
 assert.match(primitives,/bg-surface/);
 assert.match(primitives,/border-border-field/);
});

test('embedded plugin marketplace inherits the same semantic Tailwind palette',()=>{
 const theme=read('web/src/theme.css');
 const plugins=read('web/src/pages/extensions/plugin-workspace.css');
 assert.match(theme,/--color-brand:/);
 assert.match(plugins,/--accent: var\(--color-brand\)/);
 assert.match(plugins,/--bg: var\(--color-canvas\)/);
 assert.match(plugins,/--border: var\(--color-divider\)/);
 assert.doesNotMatch(plugins,/--accent: #[0-9a-f]{3,8}/i);
});

test('skill navigation distinguishes owned workflows from marketplace results',()=>{
 const extensions=read('web/src/pages/Extensions.tsx')
 const skills=read('web/src/pages/extensions/SkillLibrary.tsx')
 assert.match(extensions,/section==='skill-market'\?'catalog':'installed'/)
 assert.match(skills,/data-skill-surface=\{mode\}/)
 assert.match(skills,/mode!=='catalog'/)
 assert.match(skills,/mode!=='installed'/)
 assert.match(skills,/\/api\/skill-catalog\/import/)
 assert.match(skills,/\/api\/skills\/import-repo/)
})

test('Connections navigation keeps deep links and browser back/forward stable',async()=>{
 const {connectionSectionFromHash,connectionSectionHref}=await import('../src/utils/connectionRoute.ts')
 const sections=['channels','quick-connect','accounts','market','installed','skills','skill-market','plugins','capabilities']
 for(const section of sections){
  const href=connectionSectionHref(section)
  assert.equal(connectionSectionFromHash(href),section)
 }
 assert.equal(connectionSectionFromHash('#/connections?section=surprise'),'channels')
 assert.equal(connectionSectionFromHash('#/chat?section=skills'),'channels')
 const connections=read('web/src/pages/Connections.tsx')
 assert.match(connections,/window\.history\.pushState/)
 assert.match(connections,/addEventListener\('popstate',sync\)/)
 assert.match(connections,/onClick=\{\(\)=>navigateSection\(id\)\}/)
})

test('catalog recommendation filters do not mix local installed servers into featured results',()=>{
 const dir=read('web/src/pages/extensions/catalog/usePluginDirectory.ts')
 assert.match(dir,/filter==='featured'&&item\.featured===true/)
 assert.match(dir,/filter==='popular'&&item\.trending===true/)
})

test('overview keeps locally installed plugins visible without remote category metadata',()=>{
 const catalog=read('web/src/pages/extensions/PluginCatalog.tsx')
 assert.match(catalog,/id:'installed'.*visibleItems\.filter\(item=>item\.installed\)/)
 assert.match(catalog,/if\(shelf\.id==='installed'\)\{setInstalledOnly\(true\);setFilter\('all'\)\}/)
})
