import assert from "node:assert/strict";
import { PERSONAS, ORCHESTRATOR } from "./import-persona-archive.mjs";

assert.equal(PERSONAS.length, 9);
assert.deepEqual(PERSONAS.map(p => p.name),
  ["원데이", "투데이", "에버데이", "루시드", "조커", "루나", "루인", "별의아이", "별먼지"]);
assert.equal(new Set(PERSONAS.map(p => p.id)).size, 9);
assert.ok(PERSONAS.every(p => p.persona.length > 100 && p.files.length >= 1));
assert.equal(ORCHESTRATOR.rank, "orchestrator");
assert.ok(!PERSONAS.some(p => p.rank === "orchestrator"));
console.log("persona archive: 9 personas + orchestrator ok");
