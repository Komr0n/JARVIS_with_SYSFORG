# Этап 2 — Tool Registry, контракты и валидатор

## Выполнено

1. **Контракты инструментов** (`src-tauri/src/jarvis/tools/contracts.rs`, `src/lib/jarvis/tools-schema.ts`)
   - Определены единые структуры `ToolDefinition`, `ToolCall`, `ToolResult`, `ToolError`, `ToolErrorCode`, `ToolResultStatus`, `RiskLevel` (`R0`–`R4`), `ToolSource` (`built_in`, `plugin`, `mcp`), `TrustLevel` (`trusted_internal`, `untrusted_data`), `ToolAvailability`, `ToolCategory`, `ValidationReport`.
   - Задана версия контракта по умолчанию `1.0.0`.
   - На frontend добавлены совместимые контрактные типы и метаданные в `tools-schema.ts`.

2. **Tool Registry** (`src-tauri/src/jarvis/tools/registry.rs`)
   - Реестр `ToolRegistry` хранит метаданные всех 27 built-in / SysForge / UI инструментов: ID, имя, описание, версию контракта, JSON Schema аргументов, тип результата, категорию, уровень риска (`R0`–`R4`), необходимые scopes, поддержку отмены, таймаут, источник, доступность, флаг `side_effects` и `read_only_follow_up`.
   - Поддержано включение/отключение инструментов и безопасное удаление только внешних (`plugin`/`mcp`) записей.

3. **Tool Validator** (`src-tauri/src/jarvis/tools/validator.rs`)
   - Проверки до исполнения: наличие в Registry, доступность (`Available`), совместимость major-версии контракта, лимит размера аргументов (`65_536` байт), соответствие JSON Schema (`type`, `required`, `additionalProperties: false`, `enum`, `minLength`/`maxLength`, `minimum`/`maximum`, `items`).
   - Предметная (domain) валидация: URL схемы (`http://`/`https://` без управляющих символов), безопасные хосты для `ping_host`/`traceroute_host`, формат `item_id` для автозагрузки, запрет `PID <= 4`, проверка непустых путей без NUL.

4. **Fail-closed в `sandbox.ts` и IPC-команды** (`src-tauri/src/jarvis/tools/mod.rs`, `src-tauri/src/lib.rs`, `src/lib/jarvis/sandbox.ts`)
   - Зарегистрированы IPC-команды `tools_list`, `tools_get`, `tools_validate`.
   - `validateSkillSandbox` больше не пропускает неизвестные инструменты (`if (!required) return { valid: false, violatingTool: step.tool }`).

## Проверки

- `cargo test --manifest-path src-tauri/Cargo.toml --lib`: **58 passed; 0 failed** (0.37s).
  - Новые тесты Этапа 2: `test_valid_and_unknown_tool`, `test_incompatible_version_and_extra_args_rejected`, `test_required_fields_types_and_domain_rules`, `test_disabled_tool_rejected`.
- `node tools/test-tools-parity.cjs`: **Tool schema parity passed (26 frontend tools synced with 27 Rust registry tools)** — проверены `contractVersion`, `riskLevel`, `category`, `requiredScopes`, `timeoutMs`.
- `npm.cmd run build` (`tsc && vite build`): успешно (4.35s).

## Осталось / ограничения

- Динамическая загрузка внешних plugin/MCP манифестов относится к Этапам 8 и 10 (реестр поддерживает их регистрацию с `source: plugin|mcp`).
