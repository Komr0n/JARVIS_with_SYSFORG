# JARVIS 2.0 — Черновик Release Notes и план отката (Этап 12)

## Предварительный состав релиза

Таблица описывает запланированные компоненты и не означает, что каждый этап прошёл приёмку.

| Этап | Компонент | Ключевые файлы |
| --- | --- | --- |
| 0 | Аудит и карта миграции | `docs/architecture/*.md`, `docs/audit/security-audit.md` |
| 1 | 4 критических исправления (атомарный Approval, fail-closed, least-privilege fs, barge-in метрики) | `src-tauri/capabilities/default.json`, `agent/{guard.rs,fs_scope.rs,commands.rs}`, `lib.rs`, `voice/barge_in.rs`, `DuplicateFinder.tsx`, `DiskAnalyzer.tsx`, `FileExplorer.tsx` |
| 2 | Единый Tool Registry (27 Rust / 26 TS синхронизированы), контракты `1.0.0` и Validator | `src-tauri/src/jarvis/tools/*`, `src/lib/jarvis/{tools-schema.ts,sandbox.ts}`, `tools/test-tools-parity.cjs` |
| 3 | Единый Security Pipeline, PermissionPolicy (`R0`–`R4`), персистентный Blake3 AuditLogger с `Redactor`, `timeout_ms` и кооперативная отмена | `agent/{permission_policy.rs,executor.rs,audit.rs,sysforge_tools.rs}`, `src/lib/jarvis/tool-executor.ts` |
| 4 | Agent Core (14 состояний, `UNTRUSTED_TOOL_DATA`, redaction до `JSON.stringify`, `resumeAgentLoopAfterApproval`) | `src/lib/jarvis/{agent-loop.ts,hybrid-router.ts}`, `tools/test-agent-loop.cjs` |
| 5 | Frontend orchestration (поток событий, `AgentActivityPanel`, отмена в UI + backend, усиленный `PhysicalConfirmationModal`) | `src/store/{agentStore.ts,confirmationStore.ts}`, `src/components/JarvisUI/{AgentActivityPanel.tsx,JarvisChat.tsx,PhysicalConfirmationModal.tsx}`, `tools/test-agent-store.cjs` |
| 6 | Long-Term Memory (`memory_list`, изоляция профилей, `local_only`/`cloud_allowed`, `expires_at`, блокировка секретов) | `src-tauri/src/jarvis/long_term_memory.rs`, `src/lib/jarvis/long-term-memory.ts`, `MemoryPanel.tsx`, `orchestrator.ts` |
| 7 | Multi-Agent System / Subagents (5 ролей, пересечение scopes, запрет самоподтверждения, отмена от родителя, `detect_conflicts`) | `src-tauri/src/jarvis/agents/*`, `src/lib/jarvis/subagents.ts` |
| 8 | Plugin Manager (semver, API v1.x, зависимости, явное одобрение scopes, запрет тихого расширения при обновлении, `sandbox_note`) | `src-tauri/src/jarvis/plugins/*`, `src/lib/jarvis/plugins.ts` |
| 9 | Background Tasks & Scheduler (9 состояний, `args_hash`, безопасное восстановление без слепого повтора side effects) | `src-tauri/src/jarvis/tasks/*`, `src/lib/jarvis/tasks.ts` |
| 10 | Integration Manager & MCP (opt-in, секреты в `KeyringStore`, недоверенный MCP discovery в `Disabled`, отзыв доступа) | `src-tauri/src/jarvis/integrations/*`, `src/lib/jarvis/integrations.ts` |
| 11 | Voice hardening (телеметрия min/max/avg, `echo_reject_count`, `energy_gate_reject_count`, `aec_status`) | `src-tauri/src/voice/{barge_in.rs,mod.rs}` |
| 12 | Полная регрессия, документация, release notes и план отката | `docs/architecture/release-notes-v2.md` |

## Повторная проверка текущего дерева

- `cargo test --manifest-path src-tauri/Cargo.toml --lib voice::barge_in::tests`: **3 passed; 0 failed**.
- `cargo test --manifest-path src-tauri/Cargo.toml --lib jarvis::tasks::manager::tests`: **4 passed; 0 failed**.
- `cargo test --manifest-path src-tauri/Cargo.toml --lib jarvis::integrations::manager::tests`: **2 passed; 0 failed**.
- `npm.cmd run build` (`tsc && vite build`): успешно. Vite сообщает о динамических импортах и чанке более 800 kB.
- `git diff --check`: без ошибок.
- `python tools/stt-bench/run_bench.py`: остановлен с кодом 2, потому что нет метаданных записанного аудио и файлов WAV. WER не заявляется.

Полный Rust regression suite, release build/install и rollback не подтверждены в этом проходе.

## План миграции и хранилища

Все новые хранилища создаются автоматически в `dirs::data_dir()/sysforge/` с версионированными именами и обратной совместимостью:
- `agent-audit-v1.json` — хеш-цепочка аудита Blake3 (повреждённый файл не перезаписывается).
- `jarvis-memory-v1.json` / `jarvis-memory-v1-<profile>.json` — долговременная память (`#[serde(default)]` для полей `access`, `expires_at`, `profile_id`).
- `jarvis-plugins-v1.json` — установленные плагины и выданные scopes.
- `jarvis-tasks-v1.json` — фоновые задачи, чекпоинты и история запусков.
- `jarvis-integrations-v1.json` — метаданные интеграций **без секретов** (секреты хранятся в OS `KeyringStore`).

## План отката (Rollback Plan)

1. Откатить изменение релиза через `git revert <release-commit>` после проверки конкретного коммита и рабочего дерева.
2. Хранилища `agent-audit-v1.json`, `jarvis-plugins-v1.json`, `jarvis-tasks-v1.json`, `jarvis-integrations-v1.json` не конфликтуют со старой версией и могут быть заархивированы или удалены отдельно.
3. При откате `jarvis-memory-v1.json` сохранить резервную копию (или экспортировать через `memory_export('json')`), так как старая версия игнорирует/перезаписывает новые поля `access`/`expires_at`.
4. Пересобрать frontend (`npm.cmd run build`) и backend (`cargo build --manifest-path src-tauri/Cargo.toml`).

## Текущий статус приёмки

**Этап 12 не принят на 100%.** Повторная проверка подтверждает отдельные unit tests и frontend build, но не полную регрессию и не готовность к релизу.

Остаются обязательные пункты:

1. Этап 11: измерения barge-in и STT на записанном аудио и целевом оборудовании, оценка настоящего AEC.
2. Этап 9: живой запуск расписанной фоновой задачи. В текущем Registry нет безопасного инструмента чтения R0 без scopes, который UI разрешает планировать.
3. Этап 10: реальные интеграционные адаптеры и живой MCP JSON-RPC discovery/execution.
4. Ручной интерактивный E2E тест и проверка миграций/отката.
5. Независимый security review. Он не выполнялся в этом сеансе.
