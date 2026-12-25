const assert = require('node:assert/strict');
const fs = require('node:fs');
const ts = require('typescript');

const source = fs.readFileSync('src/lib/jarvis/agent-loop.ts', 'utf8');
const js = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.CommonJS } }).outputText;
const mod = { exports: {} };
new Function('exports', 'module', js)(mod.exports, mod);
const { runAgentLoop } = mod.exports;

async function run() {
  const initial = { response: '', actions: [{ toolName: 'get_system_status', args: {} }] };
  const execute = async () => ({ success: true });
  const controller = new AbortController();
  let start;
  const started = new Promise(resolve => { start = resolve; });
  const waiting = runAgentLoop(initial, [], () => {
    start();
    return new Promise(() => {});
  }, execute, 3, { signal: controller.signal });
  await started;
  controller.abort();
  await assert.rejects(waiting, /отменён/);

  await assert.rejects(runAgentLoop(initial, [], () => new Promise(() => {}), execute, 3,
    { deadline: Date.now() + 50 }), /время/);

  const completed = await runAgentLoop(initial, [], async () => ({ response: 'Готово', actions: [] }), execute,
    3, { deadline: Date.now() + 5000 });
  assert.equal(completed.status, 'completed');
  console.log('Model wait tests passed (3 scenarios)');
}

run().catch(error => { console.error(error); process.exitCode = 1; });
