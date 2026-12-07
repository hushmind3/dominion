import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {validateQualifications,qualify27} from '../scripts/qualify-27.mjs';

test('all 27 real product areas have source files and executable regression cases',async()=>{
 const rows=JSON.parse(await readFile(new URL('../evaluation/qualification-27.json',import.meta.url),'utf8'));
 const files=await validateQualifications(rows);
 assert.equal(rows.length,27);assert.ok(files.length>=16);
 assert.deepEqual(rows.map(x=>x.id),Array.from({length:27},(_,i)=>i+1));
 assert.ok(rows.every(r=>r.liveGate&&r.tests.length));
 const dry=await qualify27({rows});
 assert.equal(dry.items.length,27);assert.equal(dry.externalEvidence,'not tested');
 assert.ok(dry.items.every(r=>r.state==='unverified'));
 await assert.rejects(()=>validateQualifications(rows.slice(1)),/27 qualifications/);
});
