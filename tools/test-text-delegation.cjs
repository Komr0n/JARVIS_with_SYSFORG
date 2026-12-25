const assert = require('node:assert/strict');
const fs = require('node:fs');
const ts = require('typescript');
const js = ts.transpileModule(fs.readFileSync('src/lib/jarvis/text-delegation.ts', 'utf8'), {
  compilerOptions: { module: ts.ModuleKind.CommonJS },
}).outputText;
const mod = { exports: {} };
new Function('exports', 'module', js)(mod.exports, mod);
const { runTextAssignments } = mod.exports;
async function main() {
  const tasks = [{ role: 'researcher', goal: 'Сравнить варианты' }, { role: 'developer', goal: 'Описать реализацию' }];
  const signal = new AbortController().signal;
  const reports = await runTextAssignments(tasks, 'Контекст', async () => ({ response: 'Готово', actions: [] }), signal);
  assert.deepEqual(reports.map(r => r.status), ['completed', 'completed']);
  const failed = await runTextAssignments(tasks.slice(0, 1), '', async () => { throw Error('offline'); }, signal);
  assert.equal(failed[0].status, 'failed');
  const timeout = await runTextAssignments(tasks.slice(0, 1), '', () => new Promise(() => {}), signal, 20);
  assert.equal(timeout[0].status, 'timed_out');
  const controller = new AbortController();
  const pending = runTextAssignments(tasks, '', () => new Promise(() => {}), controller.signal);
  controller.abort();
  assert.equal((await pending)[0].status, 'cancelled');
  console.log('Text delegation tests passed (4 scenarios)');
}
main().catch(error => { console.error(error); process.exitCode = 1; });
