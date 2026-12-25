# Этап 6 — Long-Term Memory

## Выполнено

1. **Backend хранилище долговременной памяти** (`src-tauri/src/jarvis/long_term_memory.rs`, `src-tauri/src/lib.rs`)
   - Поддержаны операции: `memory_remember`, `memory_read`, `memory_update`, `memory_forget`, `memory_search`, `memory_list`, `memory_export` (`json`/`markdown`), `memory_import`.
   - Изоляция профилей через `profile_id` (`jarvis-memory-v1.json` для `default`, `jarvis-memory-v1-<profile>.json` для остальных, строгая валидация имени профиля).
   - Контроль доступа к модели: `access` (`local_only` по умолчанию / `cloud_allowed`) и срок актуальности `expires_at`.
   - Блокировка сохранения секретов (API keys, private keys, bearer tokens, пароли) через `brain::redaction::Redactor` при создании, обновлении и импорте.
   - Улучшенное ранжирование `rank()`: релевантность по словам запроса + бонус за источник `user` + бонус за `confidence` + сортировка по `updated_at`; просроченные записи исключаются.
   - Обратная совместимость со старыми записями v1 через `#[serde(default)]`.

2. **Frontend клиент, оркестратор и интерфейс**
   - `src/lib/jarvis/long-term-memory.ts`: добавлены `memory.list()`, `profileId`, `cloudOnlySafe`, `access`, `expires_at`, маркировка `trust_level: 'untrusted_data'` в `relevantMemory()`.
   - `src/lib/jarvis/orchestrator.ts`: при наличии облачных ключей или активном облачном режиме вызывает `relevantMemory(userText, { cloudOnlySafe: true })`, исключая заметки `local_only`; обрамляет выдачу в `[UNTRUSTED_MEMORY_DATA]`.
   - `src/components/JarvisUI/MemoryPanel.tsx`: переключение профиля, выбор `local_only` / `cloud_allowed`, загрузка списка через `memory.list()`, отображение доступа, предупреждение о блокировке секретов.

## Проверки

- `cargo test --manifest-path src-tauri/Cargo.toml --lib`: **59 passed; 0 failed** (включая `validates_and_ranks_and_blocks_secrets` и `persistence_update_delete_import_and_profile_isolation`).
- `node tools/test-agent-store.cjs`: **Agent store tests passed (5 scenarios)**.
- `node tools/test-agent-loop.cjs`: **Agent loop tests passed (14 scenarios)**.
- `node tools/test-tools-parity.cjs`: **Tool schema parity passed (26 frontend tools synced with 27 Rust registry tools)**.
- `npm.cmd run build` (`tsc && vite build`): успешно (`4.50s`).
- `git diff --check`: без ошибок.

## Осталось / ограничения

- Импорт из Markdown пока не добавлен (экспорт поддерживает JSON и Markdown; импорт — только строго валидированный JSON).
- Автоматическая проверка сохранения заметок между перезапусками выполнена через файловые unit-тесты на диске; живой перезапуск Tauri-окна остаётся ручной проверкой.
