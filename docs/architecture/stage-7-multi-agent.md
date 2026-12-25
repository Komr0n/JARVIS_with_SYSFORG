# Этап 7 — Multi-Agent System / Subagents

## Выполнено

1. **Профили 5 ролей** (`src-tauri/src/jarvis/agents/roles.rs`)
   - `researcher`, `developer`, `system_administrator`, `network_engineer`, `security_analyst`.
   - Для каждой роли задан строгий allowlist `allowed_tools`, `allowed_scopes`, `max_tool_calls`, `max_delegation_depth = 0`, `timeout_ms` и `can_self_approve = false`.

2. **Координатор делегирования** (`src-tauri/src/jarvis/agents/coordinator.rs`)
   - Эффективные права = строгое пересечение scopes роли и `parent_scopes` (никогда не шире родительской задачи).
   - Каждый вызов проходит общий `execute_pipeline_with_registry` с `requested_by = "subagent:<role>"`.
   - Субагент не может сам подтверждать `R2`/`R3` операции (возвращается `NeedsApproval`), не может превысить `MAX_GLOBAL_DELEGATION_DEPTH`.
   - Контекст субагента редактируется через `Redactor::sanitize` и ограничивается `4000` символами.
   - Отмена родителя распространяется через общий `AtomicBool` (`agents_cancel_task`).
   - Возвращается структурированный `SubagentReport` (`trust_level: untrusted_data`, `used_tools`, `facts`, `uncertainties`, `errors`, `duration_ms`).
   - Реализована `detect_conflicts()` для выявления противоречий между результатами субагентов.

3. **IPC и frontend клиент**
   - Зарегистрированы `agents_list_roles`, `agents_delegate_task`, `agents_cancel_task`, `agents_check_conflicts` в `src-tauri/src/lib.rs`.
   - Добавлен `src/lib/jarvis/subagents.ts` и типы событий `agent.subagent.started` / `agent.subagent.completed` в `src/store/agentStore.ts`.

## Проверки

- `cargo test --manifest-path src-tauri/Cargo.toml --lib`: **62 passed; 0 failed**.
  - Новые тесты Этапа 7: `test_role_allowlist_and_parent_scope_intersection`, `test_subagent_cannot_self_approve_or_exceed_depth`, `test_parent_cancellation_and_conflict_detection`.
- `npm.cmd run build` (`tsc && vite build`): успешно (`4.35s`).

## Осталось / ограничения

- Субагенты работают поверх единого координатора и профилей ролей без запуска 5 отдельных локальных LLM (экономия 4 ГБ VRAM на целевом железе).
