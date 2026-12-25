# Этап 9 — Background Tasks и Scheduler

## Выполнено

1. **TaskManager** (`src-tauri/src/jarvis/tasks/manager.rs`)
   - Состояния из `update.md §13`: `queued`, `scheduled`, `running`, `waiting`, `paused`, `completed`, `failed`, `cancelled`, `needs_approval`.
   - Сохраняемая структура: `id`, `name`, `tool_id`, `arguments`, `args_hash` (Blake3), `schedule` (`immediate` | `once` | `interval`), `allowed_scopes`, `state`, `current_step`, `checkpoint`, `history` (последние 30 запусков), `next_run_at`, `created_at`, `updated_at`, `version`.
   - Безопасность: права ограничены конкретной задачей (`TASK_SCOPE_MISSING` / `TASK_SCOPE_REVOKED`), запуск идёт через общий `execute_pipeline_with_registry` (чувствительные операции всегда требуют актуального подтверждения), изменение аргументов сбрасывает `checkpoint` и переводит в `needs_approval`.
   - Безопасное восстановление после рестарта (`recover_after_restart`): задачи, прерванные в `running` с `side_effects = true`, **не повторяются вслепую**, а переводятся в `needs_approval`; read-only задачи безопасно возвращаются в `queued`.
   - Персистентное атомарное хранение в `dirs::data_dir()/sysforge/jarvis-tasks-v1.json` и аудит ключевых событий.

2. **IPC и frontend клиент**
   - Зарегистрированы `tasks_list`, `tasks_create`, `tasks_pause`, `tasks_resume`, `tasks_cancel`, `tasks_run_now`, `tasks_revoke_scopes`, `tasks_recover` в `src-tauri/src/lib.rs`.
   - Добавлен `src/lib/jarvis/tasks.ts`.

## Проверки

- `cargo test --manifest-path src-tauri/Cargo.toml --lib`: **68 passed; 0 failed**.
  - Новые тесты Этапа 9: `test_task_lifecycle_pause_resume_cancel_and_scope_revoke`, `test_recovery_never_blindly_retries_side_effects`, `test_sensitive_task_requires_fresh_approval_and_args_change_resets_checkpoint`.
- `npm.cmd run build` (`tsc && vite build`): успешно (`7.88s`).

## Осталось / ограничения

- После автоматического восстановления просроченные `once`/`interval` задачи проверяются тикером приложения раз в секунду и запускаются через общий executor. Повторный одновременный запуск одной задачи отклоняется.
- Вкладка задач разрешает создание только из доступного read-only инструмента R0 без scopes. В текущем Registry таких инструментов нет, поэтому UI сообщает, что создание сейчас недоступно, и не назначает scopes автоматически.
- Нужна живая проверка запуска расписания в работающем настольном приложении и сценария отмены длительного инструмента. Автоматический запуск чувствительной операции остановится на существующем approval pipeline.

Полная приёмка этапа требует живой проверки в окне Tauri. Unit tests и сборка сами по себе не подтверждают работу scheduler в установленном приложении.

## Проверка интерфейса, 2026-12-25

Добавлена вкладка «Задачи» в настройках JARVIS. Она создаёт задачу, показывает расписание и историю, а также предоставляет управление паузой, продолжением и отменой через существующий IPC.

Проверка: `npm.cmd run build` прошла. Vite сообщил предупреждения о динамических импортах и размере чанка.

Автоматический тикер и создание задач реализованы. Остаётся подтвердить полный цикл по расписанию в настольном окне Tauri. Полная приёмка этапа не подтверждена.
