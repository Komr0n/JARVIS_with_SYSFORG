#!/usr/bin/env python3
"""
Interactive audio recording bench for Jarvis with SysForge.
Records user voice samples (16 kHz, 16-bit, mono WAV) for benchmark phrases.
Audio files are saved in tools/stt-bench/recordings/ (strictly gitignored).
"""

import json
import os
import sys
import time
from pathlib import Path

DATASET_PATH = Path(__file__).parent / "dataset.json"
RECORDINGS_DIR = Path(__file__).parent / "recordings"

def ensure_recordings_dir():
    RECORDINGS_DIR.mkdir(parents=True, exist_ok=True)

def record_audio_windows(output_path: Path, duration_sec: float = 4.0):
    """
    Records audio using available backend:
    1. sounddevice / pyaudio if installed.
    2. PowerShell / Windows .NET audio recording fallback.
    """
    try:
        import sounddevice as sd
        import numpy as np
        import wave

        samplerate = 16000
        print(f"  [🎙️ Запись {duration_sec} сек (16kHz mono)...]")
        recording = sd.rec(int(duration_sec * samplerate), samplerate=samplerate, channels=1, dtype='int16')
        sd.wait()

        with wave.open(str(output_path), 'wb') as wf:
            wf.setnchannels(1)
            wf.setsampwidth(2)
            wf.setframerate(samplerate)
            wf.writeframes(recording.tobytes())
        return True
    except ImportError:
        pass

    # Fallback to PowerShell Audio recorder via System.Media / MCI
    ps_script = f"""
    Add-Type -TypeDefinition @"
    using System;
    using System.Runtime.InteropServices;
    public class WinAudio {{
        [DllImport("winmm.dll", EntryPoint = "mciSendStringA", CharSet = CharSet.Ansi)]
        public static extern int mciSendString(string command, System.Text.StringBuilder buffer, int bufferSize, IntPtr hwndCallback);
    }}
"@
    [WinAudio]::mciSendString("open new type waveaudio alias recsound", $null, 0, [IntPtr]::Zero)
    [WinAudio]::mciSendString("set recsound time format ms bitspersample 16 channels 1 samplespersec 16000", $null, 0, [IntPtr]::Zero)
    [WinAudio]::mciSendString("record recsound", $null, 0, [IntPtr]::Zero)
    Start-Sleep -Seconds {duration_sec}
    [WinAudio]::mciSendString("save recsound \\"{output_path}\\"", $null, 0, [IntPtr]::Zero)
    [WinAudio]::mciSendString("close recsound", $null, 0, [IntPtr]::Zero)
    """

    import subprocess
    cmd = ["powershell", "-NoProfile", "-Command", ps_script]
    print(f"  [🎙️ Запись через Windows Audio ({duration_sec} сек)...]")
    res = subprocess.run(cmd, capture_output=True, text=True)
    return output_path.exists() and output_path.stat().st_size > 1000

def run_interactive_recording(filter_lang: str = None, category: str = None):
    ensure_recordings_dir()
    with open(DATASET_PATH, "r", encoding="utf-8") as f:
        data = json.load(f)

    phrases = data["phrases"]
    if filter_lang:
        phrases = [p for p in phrases if p["lang"] == filter_lang]
    if category:
        phrases = [p for p in phrases if p["category"] == category]

    print("\n" + "=" * 60)
    print("  JARVIS STT BENCHMARK — Стенд записи эталонных фраз")
    print(f"  Всего фраз для записи: {len(phrases)}")
    print(f"  Папка сохранения: {RECORDINGS_DIR}")
    print("=" * 60 + "\n")

    for i, item in enumerate(phrases, 1):
        p_id = item["id"]
        ref = item["reference"]
        lang = item["lang"].upper()
        out_file = RECORDINGS_DIR / f"{p_id}.wav"

        status_tag = "[УЖЕ ЗАПИСАН]" if out_file.exists() else "[НОВЫЙ]"
        print(f"\n[{i}/{len(phrases)}] {p_id} ({lang}, {item['category']}) {status_tag}")
        print(f"👉 Произнесите фразу:  \"{ref}\"")

        resp = input("Нажмите Enter для начала записи (или 's' чтобы пропустить, 'q' для выхода): ").strip().lower()
        if resp == 'q':
            print("Прервано пользователем.")
            break
        if resp == 's':
            continue

        print("  Внимание... 3... 2... 1... ГОВОРИТЕ!")
        duration = 5.0 if len(ref.split()) > 4 else 3.5
        ok = record_audio_windows(out_file, duration)
        if ok:
            print(f"  ✅ Записано: {out_file.name} ({out_file.stat().st_size} байт)")
        else:
            print("  ❌ Ошибка записи аудио.")

    print("\nЗавершено! Записанные файлы находятся в tools/stt-bench/recordings/")

if __name__ == "__main__":
    lang_arg = sys.argv[1] if len(sys.argv) > 1 and sys.argv[1] in ["ru", "en"] else None
    run_interactive_recording(filter_lang=lang_arg)
