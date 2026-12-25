# Оставшиеся проверки вне автоматического прогона

Все **программные** задачи Этапов **0–4** из `update.md` реализованы, проверены сборкой и автотестами (`58/58` Rust lib tests, `14` сценариев Agent Core, `26/27` паритет схем инструментов, `npm.cmd run build`, `git diff --check`).

## Невозможно подтвердить автоматически в headless-сеансе

| Пункт `update.md` | Причина / статус |
| --- | --- |
| Живые аппаратные замеры barge-in/AEC и STT WER | Требуются реальные микрофон и динамики (Этап 11) |
| Интерактивный E2E-прогон в запущенном Tauri UI (`PhysicalConfirmationModal` + `qwen3.5:4b`) | Требует ручного запуска настольного окна и живой Ollama |
| Создание file symlink в `test_symlink_escape_rejected` на Windows | Зависит от прав ОС (Developer Mode / Administrator) |
| Этапы 5–12 (Frontend orchestration, расширение памяти, Multi-Agent, Plugin Manager, Background Tasks, Integrations/MCP, Voice hardening, релиз) | Следующие этапы дорожной карты |
