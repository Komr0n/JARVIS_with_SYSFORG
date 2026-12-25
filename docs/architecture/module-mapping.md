# Карта соответствия модулей (Этап 0)

| Целевой компонент (`update.md`) | Существующий модуль | План для Этапов 1–4 |
| --- | --- | --- |
| `security/approvals` | `src-tauri/src/jarvis/agent/guard.rs` | Этап 1: атомарный `ApprovalManager` с привязкой к `session_id`, `task_id`, `requester`, `tool_id`, `args_hash`, TTL, single-use state machine |
| `security/policies` | `SecurityGuard::classify_action` (`guard.rs`), `terminal_guard.rs` | Этап 1: fail-closed классификация. Этап 3: `permission_policy.rs` (R0–R4, инициатор, scopes) |
| `security/filesystem` | `src-tauri/capabilities/default.json`, `sysforge_tools.rs` | Этап 1: сузить `default.json` до `$APPDATA/sysforge/**`, добавить `fs_scope.rs` с read/write/delete scopes, canonicalize, traversal/symlink/TOCTOU проверками |
| `security/audit` | `src-tauri/src/jarvis/agent/audit.rs`, `brain/redaction.rs` | Этап 3: интегрировать `Redactor` в `AuditLedger`, добавить `task_id`, `call_id`, `requester`, `outcome` |
| `voice/barge_in` | `src-tauri/src/voice/barge_in.rs`, `src-tauri/src/voice/player.rs` | Этап 1: исправить вводящие в заблуждение комментарии (`< 15ms`, AEC), добавить телеметрию фактической задержки и отделить VAD от RMS energy gate |
| `tools/registry` & `tools/contracts` | `src/lib/jarvis/tools-schema.ts`, `src/lib/jarvis/sandbox.ts`, `src-tauri/src/jarvis/agent/mcp.rs` | Этап 2: создать `src-tauri/src/jarvis/tools/{contracts.rs,registry.rs,validator.rs,mod.rs}` с единым каталогом built-in и SysForge инструментов и IPC `tools_list` / `tools_get` |
| `tools/executor` | `src/lib/jarvis/tool-executor.ts`, `src-tauri/src/jarvis/agent/commands.rs` | Этап 3: создать `src-tauri/src/jarvis/agent/executor.rs`, подключить `agent_execute_action` и `agent_confirm_and_execute`; убрать обход `isInternalUiTool` и local fallback в `tool-executor.ts` |
| `agent/core` | `src/lib/jarvis/agent-loop.ts`, `hybrid-router.ts`, `orchestrator.ts` | Этап 4: полные состояния `update.md §5.3`, контракт `ToolCall`/`ToolResult`, обработка подтверждений/ошибок/отмены/таймаутов, защита от prompt injection, возврат результатов всех разрешённых read-only инструментов |
| `memory/long_term` | `src-tauri/src/jarvis/long_term_memory.rs` | Сохранить (развитие на Этапе 6) |
| `agents/*`, `plugins/*`, `tasks/*`, `integrations/*` | Частичные прототипы (`mcp.rs`, `skill-registry.ts`, `threshold-watcher.ts`) | Вне скоупа Этапов 0–4 (Этапы 7–10) |
