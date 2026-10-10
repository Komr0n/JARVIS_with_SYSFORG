# Полный технический аудит кодовой базы Jarvis with SysForge

> **Дата аудита:** 10 октября 2026 г.  
> **Версия базы:** SysForge v1.0.0 (baseline для Jarvis with SysForge)  
> **Статус аудита:** Завершён (Этап 0)

---

## 1. Архитектурная структура и стек технологий

### 1.1. Технологический стек
- **Frontend:**
  - React 18.2, TypeScript 5.3, Vite 5.1
  - State Management: Zustand 4.5 (`windowStore.ts`, `settingsStore.ts`)
  - Styling: TailwindCSS 3.4 + Vanilla CSS переменные (cyberpunk / dark HUD темы)
  - 3D/Canvas визуализация: Three.js 0.160 (`JarvisOrb3DImpl.tsx`), WebGL/Canvas эффекты
  - Терминал: xterm.js 5.3 + xterm-addon-fit 0.8
  - Иконки: Lucide React 0.300
  - Окна/HUD: `react-rnd` 10.4 (плавающие окна SysForge)
- **Backend (Desktop Core):**
  - Язык: Rust (2021 edition)
  - Фреймворк: Tauri v2.0 (`tauri`, `tauri-build`, `tauri-plugin-shell`, `tauri-plugin-fs`, `tauri-plugin-store`, `tauri-plugin-dialog`)
  - Асинхронный рантайм: Tokio 1.x
  - Системная диагностика: `sysinfo` 0.30, `winreg` 0.52 (Windows Registry)
  - Векторные эмбеддинги: `fastembed` 7.0.1 (`MultilingualE5Small`), `tantivy` 0.26.2
  - Файловые анализаторы: `blake3` 1.x, `walkdir` 2.x, `pdf-extract` 0.12, `zip` 8.6, `usn-journal-rs` 0.4
  - Криптография: `aes-gcm` 0.10, `sha2` 0.10, `base64` 0.22, `rand` 0.8
  - Терминал PTY: `portable-pty` 0.8

### 1.2. Структура директорий
```
Jarvis/
├── docs/                          # Техническая документация, аудит, роадмап
├── public/                        # Статические ресурсы (звуки SFX, иконки)
├── src/                           # Frontend (React 18 + TS)
│   ├── apps/                      # Приложения-инструменты SysForge (developer, network, security, system)
│   ├── components/                # UI компоненты (JarvisUI: сфера, чат, настройки; WindowFrame; эффекты)
│   ├── hooks/                     # Кастомные React-хуки (useTauri, useCanvasLoop, useInterval)
│   ├── lib/
│   │   └── jarvis/                # Ядро голосового ассистента и NLU на фронтенде
│   │       ├── audio-recorder.ts  # Захват аудио, Web Audio API спектрометр
│   │       ├── audit-logger.ts    # Хранение аудита действий в localStorage / Tauri
│   │       ├── direct-commands.ts # Прямые строковые сопоставления
│   │       ├── fuzzy-matcher.ts   # Нечёткий поиск фраз
│   │       ├── hybrid-router.ts   # Многоуровневый роутер команд
│   │       ├── orchestrator.ts    # Оркестратор LLM (Tauri IPC / fetch fallback)
│   │       ├── sandbox.ts         # Уровни доступа навыков (Minimal, Standard, Full)
│   │       ├── skill-registry.ts  # Управление навыками (JSON)
│   │       ├── tool-executor.ts   # Диспетчеризация и запуск инструментов
│   │       ├── tools-schema.ts    # Описание доступных инструментов
│   │       ├── voice-service.ts   # Web Speech API обвязка и таймеры
│   │       └── whisper-stt.ts     # Облачный фолбэк (Groq, Gemini, OpenAI)
│   └── store/                     # Zustand хранилища
└── src-tauri/                     # Desktop backend (Rust)
    ├── capabilities/              # Разрешения безопасности Tauri 2 (default.json)
    ├── src/
    │   ├── bin/mft_helper.rs      # Вспомогательный бинарник чтения NTFS MFT
    │   ├── jarvis/                # Модуль NLU
    │   │   ├── intent/
    │   │   │   ├── embedding_classifier.rs # FastEmbed MultilingualE5Small + косинусное сходство
    │   │   │   ├── phrase_registry.rs      # Реестр фраз и эмбеддингов в памяти Rust
    │   │   │   └── slot_extractor.rs       # Извлечение параметров (IP, числа, тайминги)
    │   │   └── mod.rs
    │   ├── voice/mod.rs           # Заглушка нативного голосового модуля (`check_voice_availability`)
    │   ├── lib.rs                 # Основной код команд Tauri (системные функции, PTY, криптография)
    │   └── main.rs                # Точка входа Tauri
```

---

## 2. Модули Jarvis и Skill Registry

### 2.1. Контур NLU и маршрутизация команд
Выполнение команды проходит через **HybridRouter** (`src/lib/jarvis/hybrid-router.ts`):
1. **Direct Match** (`direct-commands.ts`): точные совпадения коротких системных фраз («закрой окно», «темная тема»).
2. **Fuzzy High Confidence** (`fuzzy-matcher.ts`): сопоставление по расстоянию Левенштейна с базой навыков при score $\ge 0.85$.
3. **Embedding Match** (`embedding_classifier.rs` через Tauri IPC `jarvis_match_intent`): расчет косинусного сходства входной фразы с фразами навыков с помощью `MultilingualE5Small` (порог $0.68$).
4. **Keyword Match** (`hybrid-router.ts:55-90`): эвристический поиск совпадений ключевых слов при отсутствии ONNX модели.
5. **LLM Orchestrator** (`orchestrator.ts`): при отсутствии совпадений запрос направляется в LLM (Ollama локально или Cloud провайдер) с вызовом инструментов Function Calling.

### 2.2. Skill Registry
- Хранилище: файлы JSON в `$APPDATA/sysforge/skills/{id}.json` (или `localStorage` в dev-режиме браузера).
- Валидация песочницы (`sandbox.ts`): каждый навык декларирует уровень доступа (`Minimal`, `Standard`, `Full`). Если инструмент внутри шага требует более высокий уровень, чем заявлено у навыка, регистрация блокируется.
- **Недостатки текущей реализации:**
  - Навыки хранятся в JSON, а не в человекочитаемом TOML.
  - Нет версионирования схемы навыков и хэширования неизменяемости.
  - В `src/lib/jarvis/skill-registry.ts:7` проверка `const isTauri = typeof window !== 'undefined' && '__TAURI__' in window` не учитывает Tauri v2 `__TAURI_INTERNALS__`, что может вызывать фолбэк в localStorage даже внутри десктопного окна.

---

## 3. Голосовой ввод и распознавание (Voice I/O)

### 3.1. Текущий стек голосового ввода
1. **STT (Speech-to-Text):**
   - Реализовано в `src/lib/jarvis/voice-service.ts` через браузерный `window.SpeechRecognition` / `window.webkitSpeechRecognition` (Web Speech API).
   - Запасной облачный путь: `src/lib/jarvis/whisper-stt.ts` — запись в Blob через `MediaRecorder` и отправка аудиофайла в Groq / Gemini / OpenAI по HTTP.
   - В Rust-части (`src-tauri/src/voice/mod.rs`) нативный STT полностью отсутствует (содержит лишь фиктивную функцию `check_voice_availability() -> true`).
2. **VAD (Voice Activity Detection):**
   - Полноценной нейросетевой модели VAD (например, Silero VAD) нет.
   - В `audio-recorder.ts` используется наивная эвристика средней амплитуды FFT (`volume > 12`).
   - Окончание фразы отслеживается по таймерам: `SPEECH_END_MS = 2000` и `COMMAND_WAIT_MS = 4500`.
3. **Wake Word («Джарвис»):**
   - Нет KWS-модели (Key Word Spotting) на уровне аудиопотока.
   - Микрофон слушает в бесконечном цикле через `SpeechRecognition(continuous = true)`.
   - В распознанном тексте ищется подстрока из списка: `['джарвис', 'жарвис', 'джарвиз', 'дарвис', 'jarvis', 'джарвес', 'чарвис']`.

---

## 4. ПОЧЕМУ РАСПОЗНАВАНИЕ СЕЙЧАС ПЛОХОЕ (Критический анализ)

На основе ревизии кода выявлены 5 ключевых причин плохого распознавания:

### 1. Зависимость от облачного Web Speech API в WebView2
- **Код:** `src/lib/jarvis/voice-service.ts:394-460`
- **Проблема:** Tauri на Windows работает на базе Microsoft Edge WebView2. В среде WebView2 реализация `webkitSpeechRecognition` нестабильна, требует постоянного интернет-соединения с серверами распознавания речи Microsoft, периодически падает с ошибками `network` и `aborted` и обладает задержкой от 1.5 до 3 секунд.
- **Последствие:** Джарвис не работает офлайн, часто пропускает начало речи и самопроизвольно отключается.

### 2. Отсутствие VAD и «гонка таймеров»
- **Код:** `src/lib/jarvis/voice-service.ts:449-458`, `src/lib/jarvis/audio-recorder.ts:89-105`
- **Проблема:** Web Speech API не умеет точно определять границы фразы. Для этого автор добавил таймер `SPEECH_END_MS = 2000` (2 секунды тишины). Если сделать паузу между словами — команда завершается досрочно. Если говорить в шумной комнате — фоновый шум не дает сработать таймеру 2 секунды.
- **Последствие:** Обрезка команд на полуслове либо ожидание 2 секунд перед реакцией на каждое слово.

### 3. Эвристический Wake Word поверх текста
- **Код:** `src/lib/jarvis/voice-service.ts:410-431`
- **Проблема:** Попытка поймать «Джарвис» текстовым поиском после STT приводит к постоянным перезапускам движка распознавания (`rec.onerror -> restartWakeWordRecognition`). При частых перезапусках срабатывает лимит `MAX_WAKE_WORD_RESTARTS = 100`, и прослушивание фоново умирает.
- **Последствие:** Джарвис «засыпает» и перестает реагировать на голос после нескольких минут простоя.

### 4. Семантическая путаница антонимов в FastEmbed
- **Код:** `src-tauri/src/jarvis/intent/embedding_classifier.rs:121-144`
- **Проблема:** Эмбеддинги `MultilingualE5Small` кодируют общий контекст фразы. Фразы «открой калькулятор» и «закрой калькулятор» имеют косинусное сходство $> 0.88$, так как они состоят из одного доменного слова («калькулятор») и глаголов управления. При поиске ближайшего вектора модель часто путает открытие и закрытие.
- **Последствие:** Команда «закрой калькулятор» открывает его.

### 5. Отсутствие шумоподавления и нормализации звука
- **Код:** `src/lib/jarvis/audio-recorder.ts:27-33`
- **Проблема:** Захват звука опирается на браузерные флаги `echoCancellation: true, noiseSuppression: true`, которые в Windows WebView2 часто игнорируются драйверами микрофона Realtek/AMD. Нет нормализации входного уровня 16 кГц моно, нет фильтрации кликов клавиатуры и дыхания.
- **Последствие:** Любой вдох или щелчок мыши распознается как мусорная фраза или сбивает VAD.

---

## 5. Права Tauri, Capabilities и CSP

### 5.1. Capabilities (`src-tauri/capabilities/default.json`)
```json
{
  "identifier": "default",
  "windows": ["main"],
  "permissions": [
    "core:default",
    "store:default",
    "dialog:default",
    "dialog:allow-open",
    "fs:allow-read",
    "fs:allow-write",
    "fs:allow-remove",
    {
      "identifier": "fs:scope",
      "allow": [{ "path": "$APPDATA/sysforge/**" }]
    }
  ]
}
```
- **Уязвимость / Баг скоупа:** Скоуп `fs:scope` ограничен только `$APPDATA/sysforge/**`. Любые утилиты SysForge, вызывающие официальный плагин `@tauri-apps/plugin-fs` для файлов пользователя (например, удаление дубликатов в `DuplicateFinder.tsx:96`), завершаются ошибкой доступа, если файлы лежат вне AppData.

### 5.2. CSP (`src-tauri/tauri.conf.json`)
```
default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; font-src 'self' https://fonts.gstatic.com; img-src 'self' data: blob:; connect-src 'self' ipc: http://ipc.localhost https://services.nvd.nist.gov https://api.abuseipdb.com
```
- Запросы к LLM (OpenAI, Anthropic, Gemini, Groq, Ollama) намеренно заблокированы на фронтенде политикой CSP и проксируются через бэкенд в Rust (`jarvis_llm_request`). Это правильный архитектурный паттерн безопасности (не дает фронтенду утекать в произвольные сетевые хосты).

---

## 6. Хранение секретов и безопасность

### 6.1. Шифрование API-ключей (`src-tauri/src/lib.rs:1709-1740`)
- Ключи шифруются с помощью `AES-256-GCM`.
- Функция `derive_key()` (`src-tauri/src/lib.rs:178-184`):
  ```rust
  fn derive_key() -> [u8; 32] {
      let machine_id = get_machine_guid().unwrap_or_else(|| "sysforge-fallback-salt".into());
      let mut hasher = Sha256::new();
      hasher.update(machine_id.as_bytes());
      hasher.update(b"sysforge-jarvis-v1");
      hasher.finalize().into()
  }
  ```
- **Проблема безопасности:** Ключ шифрования строится из значения реестра `HKLM\SOFTWARE\Microsoft\Cryptography\MachineGuid` с открытой солью `sysforge-jarvis-v1`. Любой непривилегированный процесс на компьютере пользователя может прочитать этот GUID и расшифровать все сохраненные API-ключи.
- **Решение:** Миграция на крейт `keyring` (Windows Credential Manager / DPAPI).

---

## 7. Места исполнения команд и системные вызовы

- **Запуск белых приложений:** `jarvis_open_system_app` (`src-tauri/src/lib.rs:684`) — запускает приложения по белому списку идентификаторов (calc, notepad, cmd и др.).
- **Запуск произвольных программ:** `jarvis_launch_registered_app` (`src-tauri/src/lib.rs:869`) — проверяет существование `.exe` на диске и запускает через `Command::new`. Требует строгого аудита и белого списка.
- **Убийство процессов:** `kill_process` (`src-tauri/src/lib.rs:1126`) — вызывает системную утилиту `taskkill /F /PID`.
- **Терминал PTY:** `create_terminal_session` (`src-tauri/src/lib.rs:1747`) — открывает настоящий PTY через `portable-pty` с шеллом `cmd.exe` или `powershell.exe`.

---

## 8. Итоги аудита и готовность к Этапу 1

Кодовая база представляет собой функциональный прототип с богатым набором инструментов, однако голосовой стек и NLU требуют коренной перестройки:
1. Заменить Web Speech API на нативный локальный движок **sherpa-onnx** в Rust (GigaAM v3 для RU, Whisper/Moonshine для EN).
2. Внедрить честный **Silero VAD** в непрерывный аудиопоток вместо таймеров.
3. Разделить намерение (глагол) и объект в NLU с добавлением негативных примеров для пар «открой/закрой».
4. Перевести хранение ключей на крейт `keyring`.
