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
