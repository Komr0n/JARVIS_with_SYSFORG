# Этап 10 — Integration Manager и MCP

## Выполнено

1. **IntegrationManager** (`src-tauri/src/jarvis/integrations/manager.rs`)
   - Поддержаны виды интеграций: `telegram`, `calendar`, `reminders`, `web_search`, `mcp_server`, `rest_api`, `monitoring`, `notifications`.
   - Все интеграции создаются отключёнными (`enabled: false`, `status: disconnected`) — только явное подключение.
   - Разрешены только `https://`, `localhost`/`127.0.0.1` и `stdio://` endpoints.
   - **Секреты:** хранятся исключительно в системном `KeyringStore` под ключом `integration:<id>`, никогда не попадают в `jarvis-integrations-v1.json`, обычные логи или ответы `integrations_list` (наружу отдаётся только `secret_configured: bool`).
   - **MCP (`update.md §14.4`):**
     - `discover_mcp_tools` не доверяет обнаруженным инструментам автоматически — все регистрируются в `ToolRegistry` под namespace `mcp.<server_id>.<tool_name>` как `ToolSource::Mcp` и `ToolAvailability::Disabled`.
     - Включение сервера не включает неодобренные инструменты.
     - Явное одобрение `approve_mcp_tool` активирует инструмент, но он всё равно проходит `ToolValidator` и `PermissionPolicy` (внешние MCP всегда требуют подтверждения).
     - `revoke` удаляет секрет из `KeyringStore`, очищает scopes, отключает интеграцию и удаляет все её MCP-инструменты из `ToolRegistry`.
   - Описания инструментов санитизируются через `Redactor::sanitize`.

2. **IPC и frontend клиент**
   - Зарегистрированы `integrations_list`, `integrations_register`, `integrations_set_enabled`, `integrations_set_secret`, `integrations_revoke`, `integrations_discover_mcp_tools`, `integrations_approve_mcp_tool` в `src-tauri/src/lib.rs`.
   - Добавлен `src/lib/jarvis/integrations.ts`.

## Проверки

- `cargo test --manifest-path src-tauri/Cargo.toml --lib`: **70 passed; 0 failed**.
  - Новые тесты Этапа 10: `test_integration_starts_disabled_and_mcp_discovery_is_untrusted`, `test_invalid_endpoint_rejected`.
- `node tools/test-agent-store.cjs`: **Agent store tests passed (5 scenarios)**.
- `node tools/test-agent-loop.cjs`: **Agent loop tests passed (14 scenarios)**.
- `node tools/test-tools-parity.cjs`: **Tool schema parity passed (26 frontend tools synced with 27 Rust registry tools)**.
- `npm.cmd run build` (`tsc && vite build`): успешно (`7.45s`).
- `git diff --check`: без ошибок.

## Осталось / ограничения

- Транспортные клиенты конкретных внешних сервисов (Telegram Bot API, CalDAV/Google Calendar, живой MCP stdio JSON-RPC транспорт) подключаются поверх `IntegrationManager` по мере необходимости.
- Живой MCP transport не реализован. Discovery в этой версии принимает уже полученный список tool descriptors через IPC, поэтому реальное обнаружение и выполнение через внешний MCP server не подтверждены.
- Настройки конкретных внешних сервисов и реальные соединения требуют интеграционных адаптеров и проверки с доступными тестовыми endpoints/credentials.
- Отображение disconnected после включения отражает фактическое состояние: разрешение на использование сохранено, соединение с сервисом не установлено.

## Проверка интерфейса, 2026-12-25

Добавлена вкладка «Интеграции» в настройках JARVIS. Она показывает записи, статус, факт наличия секрета, endpoint и число обнаруженных MCP tools. Действия управления остаются доступны через backend IPC, но UI workflow подключения здесь не реализован.

Проверка: `npm.cmd run build` прошла. Vite сообщил предупреждения о динамических импортах и размере чанка.

Сборка и unit tests менеджера прошли. Живые внешние соединения и MCP stdio JSON-RPC transport не подтверждены. Полная приёмка этапа не подтверждена.
