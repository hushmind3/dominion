// Run the exact upstream parallel/steering regression with the current
// registerAgentIpc dependency contract. Only the test composition is adapted;
// no runtime, assertions, timeout, concurrency or permission policy is replaced.
import {readFile,writeFile,unlink} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import {spawn} from 'node:child_process';
import {randomUUID} from 'node:crypto';
const upstream=new URL('../vendor/pi-desktop/',import.meta.url);
const source=new URL('scripts/e2e-send-now-subagents.mjs',upstream);
const temporary=new URL('scripts/.dominion-parallel-'+randomUUID()+'.mjs',upstream);
let code=await readFile(source,'utf8');
function replaceOnce(a,b){if(code.split(a).length!==2)throw Error('Upstream test contract changed: '+a);code=code.replace(a,b)}
replaceOnce('const root = mkdtempSync',`const { createModeRunCoordinator } = await import("../apps/desktop/electron/main/runtime/mode-runs.ts");
const { createModeCatalogService } = await import("../apps/desktop/electron/main/runtime/mode-catalog.ts");
const root = mkdtempSync`);
replaceOnce('  registerAgentIpc({',`  const modeRuns = createModeRunCoordinator({
    getHost: () => host,
    catalog: createModeCatalogService({dir: join(homeDir, ".pi", "modes")}),
    startContinuation: async () => { throw new Error("Unexpected staged continuation in Agent-mode regression"); },
    abortTurn: async () => { throw new Error("Unexpected staged abort in Agent-mode regression"); },
    notifyTurn: async () => { throw new Error("Unexpected staged notification in Agent-mode regression"); },
    logger: {app() {}}, isQuitting: () => false,
  });
  registerAgentIpc({
    modeRuns, completionNoticeTurns: new Set(),
    recordTurnStart: coordination.recordTurnStart,`);
const prompt='두 작업을 서로 다른 에이전트에게 맡기고 병렬로 실행한 다음 결과를 기다려 주세요.';
if(code.split('Start two delegates and wait.').length!==3)throw Error('Upstream natural language test contract changed');
code=code.replaceAll('Start two delegates and wait.',prompt);
replaceOnce('  const originalTurnId = activeTurns.get(sessionId);',`  assert.equal([...held.values()].filter(response => !response.writableEnded && !response.destroyed).length, 2, "Both actual model requests must overlap");
  assert.equal(abortedDelegates.size, 0);
  console.log("PASS Korean natural-language prompt: two actual delegate requests overlap before any result");
  const originalTurnId = activeTurns.get(sessionId);`);
await writeFile(temporary,code,{flag:'wx'});
try {
 const child=spawn(process.execPath,[fileURLToPath(temporary),...process.argv.slice(2)],{cwd:fileURLToPath(upstream),stdio:'inherit'});
 const exit=await new Promise((resolve,reject)=>{child.on('error',reject);child.on('exit',code=>resolve(code??1))});
 process.exitCode=exit;
} finally {await unlink(temporary);}
