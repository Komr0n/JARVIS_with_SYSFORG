# JARVIS 2.0 — целевая архитектура (Этапы 0–4)

Целевая схема следует `update.md` и сохраняет стек Rust + Tauri v2 + React + TypeScript:

```text
Frontend (React/TS)
  JarvisChat / PhysicalConfirmationModal / SysForge Apps
    |
    |  Tauri IPC (только типизированные контракты; backend — источник истины)
    v
Agent Core (src/lib/jarvis/agent-loop.ts + hybrid-router.ts + orchestrator.ts)
  - Context Builder (Conversation Memory + Long-Term Memory)
  - State Machine (14 состояний из update.md §5.3)
  - Multi-step Execution Loop (лимиты, отмена, таймауты, prompt-injection boundary)
    |
    v
Security & Execution Layer (Rust: src-tauri/src/jarvis/agent/)
  Tool Call
    -> ToolRegistry (каталог, версия контракта, JSON Schema, risk tier, scopes, источник)
    -> ToolValidator (схема, обязательные поля, типы, диапазоны, бизнес-правила, пути)
    -> PermissionPolicy (R0–R4 / T0–T3, fail-closed для unknown tools/actions)
    -> ApprovalManager (одноразовый TTL-токен, привязка к session/task/tool_id/args_hash, атомарный consume + execute)
    -> ToolExecutor (единственная точка исполнения, повторная проверка scopes, таймаут, отмена, лимит размера)
    -> ResultValidation (нормализованный ToolResult, без фиктивного success)
    -> AuditLogger (Blake3 hash chain + Redactor секретов)
    -> FilesystemScopeGuard (explicit user-selected scopes, read/write/delete раздельно, canonicalize, traversal/symlink protection)
```

## Ключевые инварианты

1. **Fail-closed:** неизвестный `tool_id`, версия, классификация или отсутствие permission всегда дают `denied`.
2. **No bypass:** ни `tool-executor.ts`, ни прямые SysForge IPC-команды с side effects не обходят Security Layer.
3. **Atomic approval:** подтверждение и исполнение выполняются атомарно (либо через строгую state machine `pending -> confirmed_once -> executing/consumed`), без повторного consume и без fallback.
4. **Least-privilege filesystem:** `src-tauri/capabilities/default.json` разрешает только `$APPDATA/sysforge/**`; доступ к пользовательским каталогам выдаётся через системный диалог и проверяется backend-логикой `FilesystemScopeGuard` непосредственно перед операцией.
5. **Untrusted tool output:** результаты инструментов возвращаются в Agent Core с метаданными `source` и `trust_level` (`untrusted_data`) и не могут менять системные правила или permissions.
6. **Honest voice metrics:** `barge_in.rs` измеряет и сообщает фактическую задержку кадров/остановки TTS и честно маркирует RMS-порог как energy gate (а не AEC).
