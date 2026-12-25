# Этап 11 — Voice hardening

## Выполнено

1. **Расширенная телеметрия и честная модель Barge-in / AEC** (`src-tauri/src/voice/barge_in.rs`, `src-tauri/src/voice/mod.rs`, `src-tauri/src/lib.rs`)
   - Добавлены поля `min_onset_to_trigger_ms`, `max_onset_to_trigger_ms`, `min_stop_latency_ms`, `max_stop_latency_ms`, `avg_stop_latency_ms`, `echo_reject_count`, `energy_gate_reject_count`, `aec_available: false`, `aec_status` (`not_integrated: RMS energy gate + VAD gating only...`).
   - Добавлены IPC-команды `voice_barge_in_configure(speech_frames_threshold, echo_gate_rms)` и `voice_barge_in_reset_stats()`.
   - Задокументирована суммарная задержка с учётом `vad.rs` (`window_size = 512`, `min_speech_duration = 0.25s`) и `barge_in.rs` (`4 × 512 @ 16 kHz = 128 ms`).

2. **Программные тесты голосового тракта**
   - `test_barge_in_interruption_and_metrics`: подтверждает отклонение громкого неречевого эха (`vad=false`, счётчик `echo_reject_count`), отклонение слабого шума ниже energy gate (`energy_gate_reject_count`), корректную остановку TTS и сброс статистики.
   - `test_barge_in_frame_sizes_and_energy_gate_fallback`: проверяет расчёт окна подтверждения для 256 (`64 ms`), 512 (`128 ms`) и 1024 (`256 ms`) сэмплов @ 16 kHz и fallback без VAD.
   - `test_barge_in_configure_and_disable`: проверяет настройку порога кадров/RMS и отключение детектора.

## Протокол аппаратных замеров (обязателен до заявления целевых показателей)

1. Запустить настольное приложение на целевой машине с подключённым микрофоном и динамиками.
2. Включить TTS, подать речь пользователя на разных расстояниях и уровнях фонового шума.
3. Снять метрики через `voice_barge_in_get_stats()` (`min/max/avg_stop_latency_ms`, `echo_reject_count`, `energy_gate_reject_count`).
4. Оценить интеграцию настоящего AEC (например, WebRTC AEC3 / `speexdsp`) отдельно от VAD и RMS energy gate.
5. Замерить STT WER на реальном наборе аудиозаписей через `tools/stt-bench/`.

## Ограничения

- **Физические замеры на реальном микрофоне/динамиках, оценка STT WER и интеграция настоящего AEC не выполнялись** в headless-окружении.
- RMS energy gate не является acoustic echo cancellation.

## Повторная проверка

- `cargo test --manifest-path src-tauri/Cargo.toml --lib voice::barge_in::tests`: **3 passed; 0 failed**.
- `python tools/stt-bench/run_bench.py`: намеренно остановлен с кодом 2. В `predictions.json` нет подтверждённых метаданных записанного аудио и WAV файлов. WER не заявляется.
- Реальные измерения latency, шум/эхо на микрофоне и динамиках не проводились. AEC в pipeline не интегрирован.

**Этап 11 не принят на 100%**, потому что аппаратные измерения и оценка реального AEC обязательны по `update.md` и не подтверждены.
