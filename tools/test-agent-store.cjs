const assert = require('node:assert/strict');
const fs = require('node:fs');
const ts = require('typescript');
const { create } = require('zustand');

const src = fs.readFileSync('src/store/agentStore.ts', 'utf8');
const js = ts.transpileModule(src, { compilerOptions: { module: ts.ModuleKind.CommonJS } }).outputText;
const mod = { exports: {} };
new Function('require', 'exports', 'module', js)(
  (name) => {
    if (name === 'zustand') return { create };
    throw new Error(`Unexpected import: ${name}`);
  },
  mod.exports,
  mod,
);
const { useAgentStore } = mod.exports;

const store = useAgentStore;
store.getState().clearHistory();

// 1. Task lifecycle & events
store.getState().startTask('task-1', 'sess-1', 'Проверить систему');
assert.equal(store.getState().activeTask.stage, 'created');
assert.equal(store.getState().events.at(-1).type, 'agent.task.created');

store.getState().updateTaskStage('awaiting_model', 0);
assert.equal(store.getState().activeTask.stage, 'awaiting_model');
assert.equal(store.getState().events.at(-1).type, 'agent.task.updated');

// 2. Tool start -> awaiting approval -> completed
store.getState().recordToolStart({ callId: 'call-1', taskId: 'task-1', toolId: 'jarvis_recycle_file' });
assert.equal(store.getState().activeTask.activeCallId, 'call-1');
assert.equal(store.getState().toolHistory.at(-1).status, 'running');
assert.equal(store.getState().events.at(-1).type, 'agent.tool.started');

store.getState().recordToolEnd({
  callId: 'call-1',
  status: 'awaiting_approval',
  durationMs: 12,
  source: 'built_in',
  trustLevel: 'trusted_internal',
  errorCode: 'APPROVAL_REQUIRED',
  message: 'Требуется подтверждение',
});
assert.equal(store.getState().activeTask.activeCallId, undefined);
assert.equal(store.getState().activeTask.steps[0].status, 'awaiting_approval');
assert.equal(store.getState().events.at(-1).type, 'agent.approval.required');

// 3. Cancellation returns active callId and updates steps
store.getState().recordToolStart({ callId: 'call-2', taskId: 'task-1', toolId: 'jarvis_analyze_disk' });
const cancelledCallId = store.getState().cancelActiveTask();
assert.equal(cancelledCallId, 'call-2');
assert.equal(store.getState().activeTask.stage, 'cancelled');
assert.equal(store.getState().activeTask.steps.find((s) => s.id === 'call-2').status, 'cancelled');
assert.equal(store.getState().events.at(-1).type, 'agent.task.cancelled');

// 4. Event buffer stays bounded at 100
for (let i = 0; i < 120; i++) {
  store.getState().emitEvent('agent.plan.updated', `step ${i}`);
}
assert.equal(store.getState().events.length, 100);

// 5. Continuation storage
store.getState().setPendingContinuation({
  pendingAction: { toolName: 'jarvis_recycle_file', args: { path: 'a.txt' } },
  context: [],
  results: [],
  round: 0,
  modelTurns: 1,
  toolCalls: 1,
  tokens: 0,
  completedKeys: [],
});
assert.equal(store.getState().pendingContinuation.pendingAction.toolName, 'jarvis_recycle_file');
store.getState().setPendingContinuation(null);
assert.equal(store.getState().pendingContinuation, null);

console.log('Agent store tests passed (5 scenarios)');
