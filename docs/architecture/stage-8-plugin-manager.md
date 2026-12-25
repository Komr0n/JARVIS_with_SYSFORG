# Этап 8 — Plugin Manager

## Выполнено

1. **Manifest и проверка совместимости** (`src-tauri/src/jarvis/plugins/manifest.rs`)
   - Поля: `id`, `name`, `version` (строгий semver `MAJOR.MINOR.PATCH`), `author`, `description`, `api_version` (совместимость с `PLUGIN_API_VERSION = 1.0.0`), `tools`, `required_scopes`, `dependencies`, `execution_type`, `integrity_hash`.
   - Честно задокументировано отсутствие OS-level sandbox (`SANDBOX_LIMITATION_NOTE`): защита компенсируется строгим `ToolRegistry`, `ToolValidator`, `PermissionPolicy` (`ToolSource::Plugin` всегда требует подтверждения), явными scopes и аудитом.

2. **PluginManager** (`src-tauri/src/jarvis/plugins/manager.rs`)
   - `preview_install`: показывает инструменты, запрашиваемые scopes, отсутствующие зависимости, совместимость API и примечание о sandbox до установки.
   - `install`: требует явного одобрения всех scopes, отклоняет несовместимый API, отсутствующие зависимости и коллизии с built-in/существующими tool IDs; устанавливает в состоянии `Disabled` и регистрирует инструменты в `ToolRegistry` как `ToolSource::Plugin` (`Disabled`).
   - `set_enabled`: проверяет, что зависимости установлены и включены; переключает доступность всех инструментов плагина в `ToolRegistry`.
   - `update`: запрещает тихое расширение scopes (`PLUGIN_SCOPE_EXPANSION_DENIED`), проверяет зависимости/коллизии, удаляет исчезнувшие инструменты.
   - `uninstall`: блокирует удаление используемого другим плагином, удаляет инструменты из `ToolRegistry`, отзывает все scopes и записывает событие в `AuditLedger`.
   - Персистентное сохранение в `dirs::data_dir()/sysforge/jarvis-plugins-v1.json`.

3. **IPC и frontend клиент**
   - Зарегистрированы `plugins_list`, `plugins_preview_install`, `plugins_install`, `plugins_set_enabled`, `plugins_update`, `plugins_uninstall` в `src-tauri/src/lib.rs`.
   - Добавлен `src/lib/jarvis/plugins.ts`.

## Проверки

- `cargo test --manifest-path src-tauri/Cargo.toml --lib`: **65 passed; 0 failed**.
  - Новые тесты Этапа 8: `test_install_enable_disable_uninstall_lifecycle`, `test_incompatible_api_and_builtin_collision_rejected`, `test_update_blocks_silent_scope_expansion_and_checks_deps`.
- `node tools/test-agent-store.cjs`: **Agent store tests passed (5 scenarios)**.
- `node tools/test-agent-loop.cjs`: **Agent loop tests passed (14 scenarios)**.
- `node tools/test-tools-parity.cjs`: **Tool schema parity passed (26 frontend tools synced with 27 Rust registry tools)**.
- `npm.cmd run build` (`tsc && vite build`): успешно (`4.33s`).
- `git diff --check`: без ошибок.

## Осталось / ограничения

- Полноценная OS-level изоляция сторонних бинарников плагинов отсутствует (прямо отражено в `sandbox_note`).
- Графический каталог/мастер установки плагинов в UI можно расширить поверх `src/lib/jarvis/plugins.ts`.
