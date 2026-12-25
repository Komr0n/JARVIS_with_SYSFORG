const assert = require('node:assert/strict');
const fs = require('node:fs');
const ts = require('typescript');
const source = fs.readFileSync('src/lib/jarvis/greetings.ts', 'utf8');
const js = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.CommonJS } }).outputText;
const mod = { exports: {} };
new Function('exports', 'module', js)(mod.exports, mod);
const { localGreeting } = mod.exports;
for (const input of ['привет', 'Привет!', 'Джарвис, привет', 'привет, Джарвис!', 'Hello', 'Good morning']) {
  assert.ok(localGreeting(input), input);
}
for (const input of ['', 'Привет, открой калькулятор', 'привет как дела', 'hello world']) {
  assert.equal(localGreeting(input), null, input);
}
console.log('Greeting tests passed (10 scenarios)');
