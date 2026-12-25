# Этап 3 — Security Pipeline и Tool Executor

## Выполнено

1. **Единый pipeline исполнения** (`src-tauri/src/jarvis/agent/executor.rs`)
   - Цепочка: `ToolRegistry lookup -> Schema Validation -> Domain Validation -> Permission Policy -> Approval Manager -> Cancellation Check -> Tool Executor -> Result Validation & Size Limit -> Audit Logger -> ToolResult`.
   - Добавлена отмена выполнения до запуска через `ACTIVE_CANCELLATIONS` и IPC `agent_cancel_execution(call_id)`.
   - Добавлено ограничение размера результата (`MAX_TOOL_RESULT_BYTES = 128_000`) с явной маркировкой `truncated: true`.
   - Результаты инструментов помечаются `source` и `trust_level` (`untrusted_data` для внешних источников, side-effect и диагностических read-only данных).

2. **Permission Policy** (`src-tauri/src/jarvis/agent/permission_policy.rs`)
   - Политика `R0`–`R4` с динамической эскалацией риска (`jarvis_recycle_file` с `permanent=true` → `R3`/`T3`; `jarvis_optimize_processes` с `dry_run=false` → `R3`/`T3`).
   - Внешние источники (`Plugin`, `Mcp`) всегда считаются недоверенными и требуют явного подтверждения (не менее `T2`).
   - Инициаторы `subagent:*`, `plugin:*`, `mcp:*` не могут автоматически выполнять действия уровня `R2`/`R3`.
   - `R4` блокируется по умолчанию (`RISK_R4_BLOCKED`).

3. **Audit Logger с redaction секретов** (`src-tauri/src/jarvis/agent/audit.rs`)
   - Интегрирован `brain::redaction::Redactor::sanitize()` для очистки `details`.
   - `args_hash` считается по канонизированному JSON (`hash_action_args`), сырые аргументы не записываются.
   - Добавлен негативный тест на redaction секретов и обнаружение подмены записи в хеш-цепочке Blake3.

4. **Устранён обход на frontend и в IPC** (`src-tauri/src/jarvis/agent/commands.rs`, `src-tauri/src/lib.rs`, `src/lib/jarvis/tool-executor.ts`, `src/components/JarvisUI/PhysicalConfirmationModal.tsx`)
   - Зарегистрированы IPC-команды `agent_execute_tool_call` и `agent_cancel_execution`.
   - Из `tool-executor.ts` полностью удалены список обхода `isInternalUiTool` и local fallback в `catch`. В Tauri-режиме **каждый** инструмент проходит backend-контур.
   - Исправлена семантика `open_app` (окна SysForge) и `open_system_app` (белый список программ ОС): `open_app` теперь делегируется в UI только после прохождения проверки и аудита.
   - `PhysicalConfirmationModal.tsx` показывает имя действия и срок действия токена.

## Проверки и доработки

- **Персистентность аудита:** `AuditLedger::with_file()` сохраняет журнал в `dirs::data_dir()/sysforge/agent-audit-v1.json` (атомарно через `.tmp` + `rename`), проверяет хеш-цепочку при загрузке, выставляет `corrupted = true` при повреждении без перезаписи доказательств; добавлена IPC-команда `agent_get_audit_integrity_status`.
- **Таймауты и кооперативная отмена:** `execute_pipeline_async()` запускает инструмент в `spawn_blocking` под `tokio::time::timeout(timeout_ms)`; при таймауте выставляется `cancel_flag`, который останавливает `analyze_disk_scoped_cancellable` и `find_duplicates_scoped_cancellable` внутри циклов обхода и хеширования. В `ToolResult` заполняется `audit_record_id`.
- `cargo test --manifest-path src-tauri/Cargo.toml --lib`: **58 passed; 0 failed** (0.37s), включая `test_audit_persists_and_detects_corrupted_file` и `test_cooperative_cancellation_stops_disk_and_duplicate_scans`.
- `npm.cmd run build` (`tsc && vite build`): успешно (4.35s).
