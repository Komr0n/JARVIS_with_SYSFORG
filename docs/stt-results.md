# STT Benchmark Status

## No valid accuracy result yet

The earlier figures in this file were not measured from speech recognition. The old benchmark copied each reference sentence into the prediction field, then printed hard-coded Russian and English accuracy values. Running the evaluator against those copied references produces 0.00% WER, which says nothing about a recognizer.

Those figures are withdrawn. There is currently no valid WER result for the app's live STT path.

## How to produce a valid result

1. Record the dataset phrases with `python tools/stt-bench/record.py`.
2. Run a real recognizer over every WAV file and write `tools/stt-bench/predictions.json` with one transcript per phrase ID. Include metadata such as:

   ```json
   {
     "metadata": {
       "source": "recorded-audio",
       "engine": "provider and model name"
     },
     "predictions": []
   }
   ```

3. Run `python tools/stt-bench/run_bench.py`. It verifies the recorded WAVs and prediction IDs before calculating WER; it does not invent transcripts or replace the prediction file.

## Current app implementation

The desktop voice service now supports the native sherpa-rs Whisper model when its encoder, decoder, and tokens files are selected in Jarvis voice settings. When no local model is loaded, it uses configured Groq, OpenAI, or Gemini STT. In Tauri, browser Web Speech text is not executed as a command because the live test produced an incorrect actionable transcript.
