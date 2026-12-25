# Аудит безопасности и критических дефектов (Этап 0)

Все пункты ниже **перепроверены по фактическому исходному коду**.

## Критические дефекты (Этап 1)

| ID | Дефект | Файл и место | Фактическое поведение | Риск |
| --- | --- | --- | --- | --- |
| SEC-01 | Неатомарный Approval Token Flow | `src-tauri/src/jarvis/agent/guard.rs`, `commands.rs`, `src/store/confirmationStore.ts`, `src/lib/jarvis/tool-executor.ts` | `confirmAction()` вызывает `agent_confirm_action(token)`, который **удаляет** токен из `pending`; затем `onConfirmSuccess` повторно вызывает `agent_execute_action(action, args, token)` и получает отказ. В `agent_execute_action` при `Ok(false)` (1-й клик T3) старый токен теряется и создаётся новый `first_confirmed = false`. Аргументы при повторном вызове не сверяются с хешем. Нет привязки к `session_id`/`task_id`/`requester`. | Неработающее подтверждение, подмена аргументов, потеря состояния T3 |
| SEC-02 | Fail-open классификация и фиктивный `success` | `guard.rs::classify_action`, `commands.rs::agent_execute_action` (`_ =>`) | Любое неизвестное действие классифицируется как `SecurityTier::T0` и попадает в ветку `_ =>`, которая возвращает `ActionExecutionOutcome::Success` с эхо-аргументами без исполнения. | Обход политик и маскировка невыполненного/неизвестного действия под успех |
| SEC-03 | Избыточные права файловой системы и отсутствие backend scope | `src-tauri/capabilities/default.json`, `sysforge_tools.rs`, `lib.rs` | `fs:scope` разрешает `$HOME/**`, `$DESKTOP/**`, `$DOCUMENT/**`, `$DOWNLOAD/**` с `fs:allow-read`, `fs:allow-write`, `fs:allow-remove`. `sysforge_tools.rs` и `DuplicateFinder.tsx` не проверяют выданный пользователем scope, canonicalize, `../` traversal, symlink escape и разделение read/write/delete. | Чтение/изменение/удаление произвольных пользовательских файлов |
| VOICE-01 | Заявленная latency `< 15ms` и RMS вместо AEC | `src-tauri/src/voice/barge_in.rs` | Заголовок заявляет `latency < 15ms`, но `speech_frames_threshold = 4` при 512 сэмплах @ 16 кГц = **128 мс** минимум. `echo_suppression_rms` является простым порогом энергии, а не AEC. Условие `vad_is_speech \|\| (rms > threshold)` может давать ложные срабатывания от громкого эха динамиков. | Недостоверные гарантии и ложные прерывания TTS |

## Высокие дефекты (Этапы 2–3)

| ID | Дефект | Файл и место | Риск |
| --- | --- | --- | --- |
| SEC-04 | Обход `SecurityGuard` и `AuditLedger` на frontend | `src/lib/jarvis/tool-executor.ts` (`isInternalUiTool` + `catch` fallback) | Почти все инструменты, включая `kill_process`, `delete_file`, `jarvis_recycle_file`, `jarvis_toggle_startup`, `jarvis_quarantine_process`, помечены как `isInternalUiTool` и не идут через `agent_execute_action`. Ошибка IPC вызывает fallback к локальной ветке. |
| SEC-05 | Прямые IPC-команды без guard/audit | `src-tauri/src/jarvis/agent/commands.rs` (`agent_recycle_file`, `agent_quarantine_process`, `agent_toggle_startup`, `agent_optimize_processes`) | Прямой вызов через IPC обходит проверку подтверждения и аудит. |
| SEC-06 | Отсутствие redaction в `AuditLedger` | `src-tauri/src/jarvis/agent/audit.rs` | Поле `details` может записать чувствительные строки/пути/секреты (тогда как `brain::redaction::Redactor` уже существует, но не используется в аудите). |
| SEC-07 | `encrypt_secret` / `decrypt_secret` используют ключ из `MachineGuid` | `src-tauri/src/lib.rs` (`derive_key`) | Устаревший helper (оставлен для обратной совместимости; новые ключи должны использовать `KeyringStore`). Необходимо документировать и не использовать для новых секретов. |
| SEC-08 | Отсутствие валидации JSON Schema и версий контракта | `tools-schema.ts`, `commands.rs` | Аргументы tools читаются через `.unwrap_or(...)` без строгой проверки обязательных полей, типов и диапазонов. |
| SEC-09 | `sandbox.ts::validateSkillSandbox` пропускает неизвестные инструменты | `src/lib/jarvis/sandbox.ts:75` | `if (!required) continue;` — fail-open при регистрации навыка с неизвестным инструментом. |
| SEC-10 | `inspect_ssl` строит PowerShell/sh строку интерполяцией | `src-tauri/src/lib.rs` | Защищено `validate_host` (только алфанумерики, `.`, `-`, `:`), но требуется сохранять жёсткую проверку и не ослаблять её. |
| SEC-11 | `open_path_in_explorer` / `open_file_externally` / `jarvis_launch_registered_app` | `src-tauri/src/lib.rs` | Принимают произвольный путь без проверки scope или белого списка. (Будет учтено в ограничениях и последующем hardening.) |

## Примечание о старых замечаниях

- `docs/AUDIT.md` ранее указывал, что `fs:scope` содержит только `$APPDATA/sysforge/**` и что `isTauri` не проверяет `__TAURI_INTERNALS__`. **По актуальному коду оба утверждения устарели:** `default.json` был расширен до `$HOME/**`, `$DESKTOP/**`, `$DOCUMENT/**`, `$DOWNLOAD/**`, а `skill-registry.ts` уже проверяет `__TAURI_INTERNALS__`.
- `KeyringStore` и `Redactor` уже присутствуют в `src-tauri/src/jarvis/brain/`.
