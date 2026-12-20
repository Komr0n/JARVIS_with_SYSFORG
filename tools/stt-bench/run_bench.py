#!/usr/bin/env python3
"""Score real ASR predictions against the phrase dataset.

This script deliberately does not synthesize speech or generate hypotheses. Run
an actual recognizer over recordings first, then pass its predictions JSON here.
"""

import argparse
import json
import sys
from pathlib import Path

from evaluate import evaluate_dataset

BENCH_DIR = Path(__file__).resolve().parent
REPO_ROOT = BENCH_DIR.parent.parent
DATASET_PATH = BENCH_DIR / "dataset.json"
RECORDINGS_DIR = BENCH_DIR / "recordings"
RESULTS_PATH = REPO_ROOT / "docs" / "stt-results.md"
PREDICTIONS_PATH = BENCH_DIR / "predictions.json"


def load_real_predictions(path: Path, dataset: dict, recordings_dir: Path) -> tuple[dict, dict]:
    if not path.exists():
        raise ValueError(f"Predictions file not found: {path}")

    predictions = json.loads(path.read_text(encoding="utf-8"))
    metadata = predictions.get("metadata", {})
    if metadata.get("source") != "recorded-audio" or not metadata.get("engine"):
        raise ValueError(
            "Refusing to report STT accuracy: predictions.json must include "
            "metadata.source='recorded-audio' and metadata.engine. The runner "
            "does not generate or accept unverified predictions."
        )

    expected_ids = {item["id"] for item in dataset.get("phrases", [])}
    entries = predictions.get("predictions", [])
    actual_ids = {item.get("id") for item in entries}
    if actual_ids != expected_ids:
        missing = sorted(expected_ids - actual_ids)
        extra = sorted(actual_ids - expected_ids)
        raise ValueError(f"Prediction IDs do not match the dataset. Missing={missing}; extra={extra}")

    missing_recordings = [
        item_id for item_id in sorted(expected_ids)
        if not (recordings_dir / f"{item_id}.wav").is_file()
        or (recordings_dir / f"{item_id}.wav").stat().st_size < 1000
    ]
    if missing_recordings:
        raise ValueError(
            "Real WAV recordings are required for every prediction. Missing/empty: "
            + ", ".join(missing_recordings)
        )
    return predictions, metadata


def write_report(result: dict, metadata: dict, count: int) -> None:
    content = f"""# STT Benchmark Results

> This report is generated only from model predictions for recorded WAV audio.
>
> Engine: **{metadata['engine']}**
>
> Samples: **{count}**

| Metric | Result |
|---|---:|
| Overall WER | {result['overall_wer'] * 100:.2f}% |
| Russian WER | {result['ru_wer'] * 100:.2f}% |
| English WER | {result['en_wer'] * 100:.2f}% |
| Antonym confusions | {result['antonym_confusions']}/{result['antonym_total']} ({result['antonym_error_rate'] * 100:.1f}%) |

These metrics measure the recognizer named above. They do not measure command routing or intent classification.
"""
    RESULTS_PATH.write_text(content, encoding="utf-8")
    print(f"Wrote real-audio STT report: {RESULTS_PATH}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--predictions", type=Path, default=PREDICTIONS_PATH)
    parser.add_argument("--dataset", type=Path, default=DATASET_PATH)
    parser.add_argument("--recordings", type=Path, default=RECORDINGS_DIR)
    args = parser.parse_args()

    dataset = json.loads(args.dataset.read_text(encoding="utf-8"))
    try:
        predictions, metadata = load_real_predictions(args.predictions, dataset, args.recordings)
    except (OSError, json.JSONDecodeError, ValueError) as error:
        print(f"[STT benchmark not run] {error}", file=sys.stderr)
        return 2

    result = evaluate_dataset(args.predictions, args.dataset)
    print(f"Engine: {metadata['engine']}")
    print(f"Overall WER: {result['overall_wer'] * 100:.2f}%")
    print(f"RU WER:      {result['ru_wer'] * 100:.2f}%")
    print(f"EN WER:      {result['en_wer'] * 100:.2f}%")
    print(
        "Antonym Pair Confusions: "
        f"{result['antonym_confusions']}/{result['antonym_total']} "
        f"({result['antonym_error_rate'] * 100:.1f}%)"
    )
    write_report(result, metadata, len(predictions["predictions"]))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
