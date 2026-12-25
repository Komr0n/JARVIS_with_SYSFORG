# Этап 1 — четыре критических исправления

## Выполнено

1. **Атомарный Approval Token Flow** (`src-tauri/src/jarvis/agent/guard.rs`, `commands.rs`, `src/store/confirmationStore.ts`)
   - `PendingConfirmation` теперь привязан к `action`, каноническому хешу аргументов (`Blake3` с рекурсивной сортировкой ключей JSON), `session_id`, `task_id`, `requested_by`, `TTL` (60 с) и явной state machine (`Pending -> FirstConfirmed -> Consumed | Cancelled | Expired`).
   - Исправлена ошибка T3 двойного подтверждения: первый клик переводит **тот же самый** токен в `FirstConfirmed` без создания нового токена.
   - `agent_confirm_action` стал атомарной операцией `confirm-and-execute`: он потребляет токен под блокировкой и исполняет сохранённое действие с сохранёнными аргументами (защита от подмены и replay).
   - `confirmationStore.ts` больше не делает повторный вызов `agent_execute_action` после `agent_confirm_action`, и не имитирует подтверждение в браузерном режиме.
   - Ошибки после consume возвращаются честно, без повторных попыток и fallback.

2. **Fail-Closed для неизвестных действий** (`src-tauri/src/jarvis/agent/guard.rs`, `commands.rs`)
   - `SecurityGuard::classify_action()` возвращает `Option<SecurityTier>`; неизвестное или пустое действие возвращает `None` и отклоняется с кодом `UNKNOWN_ACTION`.
   - Удалена ветка `_ => Success` в `agent_execute_action`; неизвестные и нереализованные действия всегда возвращают `Denied` и журналируются.
   - Прямой `run_shell` / `terminal_exec` через `agent_execute_action` больше не имитирует отправку в терминал (`SHELL_NOT_SUPPORTED`).

3. **Least-Privilege Filesystem** (`src-tauri/capabilities/default.json`, `src-tauri/src/jarvis/agent/fs_scope.rs`, `sysforge_tools.rs`, `src/apps/system/DuplicateFinder.tsx`)
   - Из `default.json` удалены широкие разрешения `$HOME/**`, `$DESKTOP/**`, `$DOCUMENT/**`, `$DOWNLOAD/**`; оставлен только `$APPDATA/sysforge/**`.
   - Реализован `FsScopeManager` с раздельными правами `read`, `write`, `delete`, canonicalize, защитой от `../` traversal, зарезервированных системных имён, symlink escape, проверкой `recheck_before_operation` (TOCTOU) и отзывом scopes.
   - Добавлены IPC-команды `agent_grant_fs_scope`, `agent_revoke_fs_scope`, `agent_list_fs_scopes`.
   - `agent_analyze_disk`, `agent_find_duplicates`, `agent_recycle_file`, `delete_file` используют `*_scoped` обёртки.
   - `DuplicateFinder.tsx` переведён с `@tauri-apps/plugin-fs::remove` на временный явный `delete` scope + `agent_recycle_file` (перемещение в Корзину) с немедленным отзывом scope в `finally`.

4. **Инструментирование и честная модель Barge-in/AEC** (`src-tauri/src/voice/barge_in.rs`, `src-tauri/src/voice/mod.rs`)
   - Удалены недостоверные заявления про `< 15ms` и наличие AEC.
   - `BargeInStats` возвращает фактические поля: `sample_rate_hz`, `last_frame_samples`, `speech_frames_threshold`, `min_confirmation_window_ms` (128 мс при 4 × 512 @ 16 kHz), `last_onset_to_trigger_ms`, `last_stop_latency_ms`, `aec_available: false`, `echo_gate_rms`.
   - Когда VAD активен, требуется одновременное срабатывание `vad_is_speech && rms > echo_gate_rms`, чтобы громкое неречевое эхо динамиков не прерывало TTS.

## Проверки

- `cargo test --manifest-path src-tauri/Cargo.toml --lib`: **46 passed; 0 failed** (0.37s).
  - Покрыты: `test_double_confirmation_t3_same_token`, `test_args_action_and_context_tampering_rejected`, `test_ttl_expiration_and_cancellation`, `test_concurrent_consume_allows_only_one_winner`, `test_tier_classification_and_fail_closed`, `test_unknown_action_fails_closed_without_fake_success`, `test_unscoped_file_operation_denied_even_with_args`, `test_t3_requires_double_confirmation_and_rejects_replay`, `test_allowed_and_outside_scope`, `test_traversal_and_special_paths_rejected`, `test_separate_read_write_delete_permissions`, `test_revoke_and_toctou_detection`, `test_symlink_escape_rejected`, `test_barge_in_interruption_and_metrics`, `test_barge_in_energy_gate_fallback_without_vad`.
- `npm.cmd run build` (`tsc && vite build`): успешно (4.43s).

## Осталось / ограничения

- Реальное аппаратное измерение barge-in на микрофоне/динамиках и интеграция настоящего AEC остаются на Этап 11.
- На Windows создание file symlink в тесте `test_symlink_escape_rejected` зависит от прав ОС (Developer Mode/Admin).
- **Обновление:** все старые файловые IPC-команды в `src-tauri/src/lib.rs` (`scan_directory_sizes`, `find_duplicate_files`, `search_files_by_name`, `search_files_by_content`, `index_folder_for_content`, `open_path_in_explorer`, `open_file_externally`) переведены на `FsScopeManager::validate_path(..., FsPermission::Read, true)`, а `jarvis_launch_registered_app` проверяет канонический `.exe` и присутствие в реестре App Paths либо в разрешённом scope. `DiskAnalyzer.tsx`, `DuplicateFinder.tsx`, `FileExplorer.tsx` запрашивают явный `read` scope при выборе папки/диска и не делают молчаливый fallback на `C:\` / `C:\Users`. Добавлен тест защиты от префиксной коллизии каталогов (`allowed` vs `allowed_sibling`).
