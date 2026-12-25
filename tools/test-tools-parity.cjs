const assert = require('node:assert/strict');
const fs = require('node:fs');
const ts = require('typescript');

// Load TS tools-schema.ts
const tsSrc = fs.readFileSync('src/lib/jarvis/tools-schema.ts', 'utf8');
const js = ts.transpileModule(tsSrc, { compilerOptions: { module: ts.ModuleKind.CommonJS } }).outputText;
const mod = { exports: {} };
new Function('exports', 'module', js)(mod.exports, mod);
const { JARVIS_TOOLS } = mod.exports;

// Parse Rust registry.rs built-in entries
const rustSrc = fs.readFileSync('src-tauri/src/jarvis/tools/registry.rs', 'utf8');
const rustTools = new Map();
const entryRegex = /builtin_tool\(\s*"([^"]+)",[\s\S]*?ToolCategory::(\w+),\s*RiskLevel::(R\d),\s*&\[([^\]]*)\],\s*([\d_]+),/g;
let match;
while ((match = entryRegex.exec(rustSrc)) !== null) {
  const [, id, category, risk, scopesRaw, timeoutRaw] = match;
  const scopes = [...scopesRaw.matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  rustTools.set(id, {
    category: category.toLowerCase(),
    riskLevel: risk,
    requiredScopes: scopes,
    timeoutMs: Number(timeoutRaw.replace(/_/g, '')),
  });
}

assert.ok(rustTools.size >= 26, `Expected >=26 Rust built-in tools, found ${rustTools.size}`);
for (const tool of JARVIS_TOOLS) {
  const rust = rustTools.get(tool.name);
  assert.ok(rust, `Frontend tool '${tool.name}' is missing in Rust ToolRegistry`);
  assert.equal(tool.contractVersion, '1.0.0', `${tool.name}: contractVersion mismatch`);
  assert.equal(tool.riskLevel, rust.riskLevel, `${tool.name}: riskLevel mismatch (${tool.riskLevel} vs ${rust.riskLevel})`);
  assert.equal(tool.category, rust.category, `${tool.name}: category mismatch (${tool.category} vs ${rust.category})`);
  assert.deepEqual(tool.requiredScopes, rust.requiredScopes, `${tool.name}: requiredScopes mismatch`);
  assert.equal(tool.timeoutMs, rust.timeoutMs, `${tool.name}: timeoutMs mismatch (${tool.timeoutMs} vs ${rust.timeoutMs})`);
}

console.log(`Tool schema parity passed (${JARVIS_TOOLS.length} frontend tools synced with ${rustTools.size} Rust registry tools)`);
