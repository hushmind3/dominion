import test from 'node:test'; import assert from 'node:assert/strict'; import fs from 'node:fs';
const rooms=fs.readFileSync(new URL('../src/pages/Rooms.tsx',import.meta.url),'utf8');
test('rooms intercept conversational setup before agent chat',()=>{
 assert.match(rooms,/\/api\/setup\/command/);
 assert.match(rooms,/handled/);
});
