# Third-Party Dependencies and License Registry

> **Политика лицензий:**
> Все сторонние зависимости, библиотеки и утилиты проверяются перед включением.
> **Строгий запрет:** Код из проекта `Priler/jarvis` (лицензия CC BY-NC-SA 4.0) **не копируется**. Из него разрешено заимствовать исключительно архитектурные паттерны, концепции и структуры данных.

---

## 1. Rust Крейты (Backend)

| Название | Лицензия | Источник | Назначение |
|---|---|---|---|
| `tauri` v2.x | MIT / Apache-2.0 | [tauri-apps/tauri](https://github.com/tauri-apps/tauri) | Десктопный фреймворк и системные биндинги |
| `tokio` v1.x | MIT | [tokio-rs/tokio](https://github.com/tokio-rs/tokio) | Асинхронный многопоточный рантайм |
| `sysinfo` v0.30 | MIT | [GuillaumeGomez/sysinfo](https://github.com/GuillaumeGomez/sysinfo) | Сбор метрик CPU, RAM, дисков, процессов |
| `fastembed` v7.x | Apache-2.0 | [Anush008/fastembed-rs](https://github.com/Anush008/fastembed-rs) | Локальные векторные эмбеддинги (`MultilingualE5Small`) |
| `tantivy` v0.26 | MIT | [quickwit-oss/tantivy](https://github.com/quickwit-oss/tantivy) | Локальный поисковый полнотекстовый движок |
| `portable-pty` v0.8 | MIT | [wez/wezterm](https://github.com/wez/wezterm) | Псевдотерминал для запуска оболочек (PowerShell / cmd) |
| `blake3` v1.x | CC0-1.0 / Apache-2.0 | [BLAKE3-team/BLAKE3](https://github.com/BLAKE3-team/BLAKE3) | Сверхбыстрое криптографическое хеширование файлов |
| `aes-gcm` v0.10 | MIT / Apache-2.0 | [RustCrypto/AEADs](https://github.com/RustCrypto/AEADs) | Аутентифицированное симметричное шифрование |
| `keyring` v4.2 | MIT / Apache-2.0 | [open-source-cooperative/keyring-rs](https://github.com/open-source-cooperative/keyring-rs) | Безопасное системное хранилище секретов (Windows Credential Manager) |
| `sherpa-rs` / `sherpa-onnx` | Apache-2.0 | [thewh1teagle/sherpa-rs](https://github.com/thewh1teagle/sherpa-rs) | Локальный нативный движок Silero VAD, STT (Whisper, ZipFormer, SenseVoice, Moonshine) |
| `cpal` | Apache-2.0 | [RustAudio/cpal](https://github.com/RustAudio/cpal) | Низкоуровневый кроссплатформенный захват аудио с микрофона |
| `hound` | Apache-2.0 | [ruuda/hound](https://github.com/ruuda/hound) | Чтение и запись WAV аудио файлов в 16 кГц |
| `genai` v0.2.4 | MIT / Apache-2.0 | [jeremychone/rust-genai](https://github.com/jeremychone/rust-genai) | Универсальный роутер LLM провайдеров (Ollama, Gemini, OpenAI, Claude, Groq) |
| `regex` v1.13 | MIT / Apache-2.0 | [rust-lang/regex](https://github.com/rust-lang/regex) | Санитизация и фильтрация конфиденциальных путей и секретов перед отправкой в облако |
| `trash` v5.2 | MIT / Apache-2.0 | [Byron/trash-rs](https://github.com/Byron/trash-rs) | Безопасное перемещение файлов в Корзину Windows (Recycle Bin) |

---

## 2. NPM Пакеты (Frontend)

| Название | Лицензия | Источник | Назначение |
|---|---|---|---|
| `react` / `react-dom` v18.2 | MIT | [facebook/react](https://github.com/facebook/react) | Базовая библиотека пользовательского интерфейса |
| `zustand` v4.5 | MIT | [pmndrs/zustand](https://github.com/pmndrs/zustand) | Легковесный менеджер глобального состояния |
| `three` v0.160 | MIT | [mrdoob/three.js](https://github.com/mrdoob/three.js) | 3D-графика и рендеринг сферы Jarvis Orb |
| `xterm` / `xterm-addon-fit` v5.3 | MIT | [xtermjs/xterm.js](https://github.com/xtermjs/xterm.js) | Эмулятор терминала в браузере |
| `lucide-react` v0.300 | ISC | [lucide-icons/lucide](https://github.com/lucide-icons/lucide) | Векторные иконки интерфейса |
| `tailwindcss` v3.4 | MIT | [tailwindlabs/tailwindcss](https://github.com/tailwindlabs/tailwindcss) | Утилитарный CSS фреймворк |
| `vite` v5.1 | MIT | [vitejs/vite](https://github.com/vitejs/vite) | Сборщик фронтенда |

---

## 3. Модели синтеза речи и клонирования (Stage 6)

| Модель / Технология | Лицензия | Разработчик / Источник | Назначение и ограничения |
|---|---|---|---|
| **Piper TTS (VITS ONNX)** | MIT / Apache-2.0 | [rhasspy/piper](https://github.com/rhasspy/piper) | Быстрый локальный синтез RU (Dmitri/Irina) и EN (Lessac) без VRAM |
| **Kokoro-82M** | Apache-2.0 | [hexgrad/Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) | Студийный синтез английской речи (82M параметров) через sherpa-onnx |
| **F5-TTS** | MIT (Permissive) | [SWivid/F5-TTS](https://github.com/SWivid/F5-TTS) | Рекомендуемый движок клонирования голоса по 6–15 сек референсу. Flow Matching, чистый RU/EN |
| **Coqui XTTS-v2** | CPML (Coqui Public Model License) | [coqui-ai/TTS](https://github.com/coqui-ai/TTS) | Мультиязычное клонирование. Некоммерческая лицензия — строго для личного использования |
| **OpenVoice v2** | MIT (Код) / CC-BY-NC 4.0 (Веса) | [myshell-ai/OpenVoice](https://github.com/myshell-ai/OpenVoice) | Быстрый конвертер тембра голоса |

---

## 4. Референсные проекты (Только концепции и паттерны)

| Проект | Лицензия | Как используется |
|---|---|---|
| **Priler/jarvis** | CC BY-NC-SA 4.0 | **Код не копируется.** Изучаются только паттерны наборов команд и структура слоев NLU |
| **salute-developers/GigaAM** | Apache-2.0 / MIT (веса open-source) | Модели распознавания русской речи через sherpa-onnx |
| **guarded-computer-use-mcp** | MIT | Паттерн подтверждения критических действий кликом и неизменяемый аудит-лог |
| **Czkawka** | MIT | Алгоритмический подход к поиску дубликатов файлов |
| **SquirrelDisk** | MIT | Паттерн быстрого сканирования дискового пространства на Rust |
