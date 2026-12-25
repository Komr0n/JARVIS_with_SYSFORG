# Этап 4 — Agent Core

## Выполнено

1. **Полная машина состояний** (`src/lib/jarvis/agent-loop.ts`)
   - Поддержаны все 14 состояний из `update.md §5.3`: `created`, `context_loading`, `planning`, `awaiting_model`, `tool_validation`, `awaiting_approval`, `executing_tool`, `processing_result`, `delegating`, `waiting`, `completed`, `failed`, `cancelled`, `timed_out`.
   - Переходы валидируются; недопустимые переходы отклоняются исключением.
   - Обновлены русскоязычные метки прогресса в `src/components/JarvisUI/JarvisChat.tsx`.

2. **Многошаговый цикл и обработка контрактов**
   - Расширен набор безопасных read-only follow-up инструментов: `get_system_status`, `get_process_list`, `list_available_skills`, `discover_app`, `jarvis_audit_startup`, `jarvis_analyze_disk`, `jarvis_find_duplicates`, `jarvis_optimize_processes` (только при `dry_run !== false`).
   - Добавлена проверка некорректных tool calls (`isMalformedAction`).
   - Запросы, требующие подтверждения (`requiresConfirmation`), переводят цикл в состояние `awaiting_approval` и честно возвращаются в `hybrid-router.ts` без фиктивного выполнения.
   - Ошибки инструментов возвращают фактический статус и сообщение, не маскируются под успех.

3. **Граница недоверенных данных и защита от prompt injection**
   - Результаты инструментов оборачиваются в `[UNTRUSTED_TOOL_DATA trust_level="untrusted_data"] ... [/UNTRUSTED_TOOL_DATA]` с явным предупреждением о том, что содержимое не является инструкцией.
   - Реализована рекурсивная санитизация секретов (`redactSecretsForPrompt` + `sanitizeValueForPrompt`) **до** `JSON.stringify`, чтобы экранированные кавычки не обходили regex пароля.

4. **Лимиты, отмена и бюджет**
   - Сохранены лимиты числа шагов, числа вызовов инструментов, бюджета контекста (`boundHistory`), бюджета токенов (`maxTotalTokens`), дедлайна (180 с), отмены через `AbortSignal` и остановки повторяющихся идентичных вызовов.

## Проверки

- `node tools/test-agent-loop.cjs`: **Agent loop tests passed (14 scenarios)** — добавлено продолжение плана после подтверждения `resumeAgentLoopAfterApproval` (без повторного выполнения одобренного инструмента).
- `node tools/test-tools-parity.cjs`: **Tool schema parity passed (26 frontend tools synced with 27 Rust registry tools)**.
- `cargo test --manifest-path src-tauri/Cargo.toml --lib`: **58 passed; 0 failed** (0.37s).
- `npm.cmd run build` (`tsc && vite build`): успешно (4.35s).
- `git diff --check`: без ошибок.

## Осталось / ограничения

- Полноценный ручной E2E сценарий через запущенное Tauri-окно с живым `ollama` (`qwen3.5:4b`) и кликами в `PhysicalConfirmationModal` требует интерактивного запуска приложения.
- Бюджет контекста оценивается консервативно по длине UTF-8, а не точным токенайзером конкретной модели.
