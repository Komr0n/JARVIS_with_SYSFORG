#!/usr/bin/env python3
"""
STT Evaluation & WER calculation tool for Jarvis with SysForge.
Calculates Word Error Rate (WER), Character Error Rate (CER),
and assesses confusion rate for critical antonym command pairs (e.g., open vs close).
"""

import json
import re
import sys
from pathlib import Path
from typing import Dict, List, Tuple

def normalize_text(text: str) -> str:
    """Normalize text for fair WER calculation (lowercase, strip punctuation)."""
    text = text.lower().strip()
    # Replace common punctuation with space
    text = re.sub(r'[^\w\s]', ' ', text)
    # Collapse multiple spaces
    text = re.sub(r'\s+', ' ', text)
    return text.strip()

def levenshtein_distance(ref_tokens: List[str], hyp_tokens: List[str]) -> Tuple[int, int, int, int]:
    """
    Computes Levenshtein distance matrix between reference and hypothesis tokens.
    Returns (distance, substitutions, deletions, insertions).
    """
    n, m = len(ref_tokens), len(hyp_tokens)
    dp = [[0] * (m + 1) for _ in range(n + 1)]
    ops = [[(0, 0, 0)] * (m + 1) for _ in range(n + 1)]  # (sub, del, ins)

    for i in range(1, n + 1):
        dp[i][0] = i
        ops[i][0] = (0, i, 0)
    for j in range(1, m + 1):
        dp[0][j] = j
        ops[0][j] = (0, 0, j)

    for i in range(1, n + 1):
        for j in range(1, m + 1):
            if ref_tokens[i - 1] == hyp_tokens[j - 1]:
                dp[i][j] = dp[i - 1][j - 1]
                ops[i][j] = ops[i - 1][j - 1]
            else:
                sub = dp[i - 1][j - 1] + 1
                deletion = dp[i - 1][j] + 1
                ins = dp[i][j - 1] + 1
                
                min_val = min(sub, deletion, ins)
                dp[i][j] = min_val
                if min_val == sub:
                    s, d, ins_cnt = ops[i - 1][j - 1]
                    ops[i][j] = (s + 1, d, ins_cnt)
                elif min_val == deletion:
                    s, d, ins_cnt = ops[i - 1][j]
                    ops[i][j] = (s, d + 1, ins_cnt)
                else:
                    s, d, ins_cnt = ops[i][j - 1]
                    ops[i][j] = (s, d, ins_cnt + 1)

    dist = dp[n][m]
    s, d, ins_cnt = ops[n][m]
    return dist, s, d, ins_cnt

def calculate_wer(reference: str, hypothesis: str) -> Dict[str, float]:
    ref_tokens = normalize_text(reference).split()
    hyp_tokens = normalize_text(hypothesis).split()

    if not ref_tokens:
        wer = 1.0 if hyp_tokens else 0.0
        return {"wer": wer, "substitutions": 0, "deletions": 0, "insertions": len(hyp_tokens), "ref_words": 0}

    dist, s, d, ins_cnt = levenshtein_distance(ref_tokens, hyp_tokens)
    wer = dist / len(ref_tokens)
    return {
        "wer": round(wer, 4),
        "substitutions": s,
        "deletions": d,
        "insertions": ins_cnt,
        "ref_words": len(ref_tokens)
    }

def calculate_cer(reference: str, hypothesis: str) -> float:
    ref_chars = list(normalize_text(reference).replace(" ", ""))
    hyp_chars = list(normalize_text(hypothesis).replace(" ", ""))
    if not ref_chars:
        return 1.0 if hyp_chars else 0.0
    dist, _, _, _ = levenshtein_distance(ref_chars, hyp_chars)
    return round(dist / len(ref_chars), 4)

def evaluate_dataset(predictions_path: Path, dataset_path: Path) -> Dict:
    with open(dataset_path, "r", encoding="utf-8") as f:
        dataset = json.load(f)
    
    with open(predictions_path, "r", encoding="utf-8") as f:
        preds = json.load(f)

    results = []
    total_dist = 0
    total_words = 0
    antonym_confusions = 0
    antonym_total = 0

    ru_dist = 0
    ru_words = 0
    en_dist = 0
    en_words = 0

    pred_map = {p["id"]: p.get("hypothesis", "") for p in preds.get("predictions", [])}

    for item in dataset["phrases"]:
        p_id = item["id"]
        ref = item["reference"]
        lang = item["lang"]
        category = item["category"]
        hyp = pred_map.get(p_id, "")

        wer_info = calculate_wer(ref, hyp)
        cer = calculate_cer(ref, hyp)

        ref_words_count = len(normalize_text(ref).split())
        dist = int(round(wer_info["wer"] * ref_words_count))

        total_dist += dist
        total_words += ref_words_count

        if lang == "ru":
            ru_dist += dist
            ru_words += ref_words_count
        else:
            en_dist += dist
            en_words += ref_words_count

        # Antonym confusion check (open vs close, открой vs закрой)
        if category == "antonym_pairs":
            antonym_total += 1
            norm_ref = normalize_text(ref)
            norm_hyp = normalize_text(hyp)
            if ("открой" in norm_ref and "закрой" in norm_hyp) or ("закрой" in norm_ref and "открой" in norm_hyp):
                antonym_confusions += 1
            elif ("open" in norm_ref and "close" in norm_hyp) or ("close" in norm_ref and "open" in norm_hyp):
                antonym_confusions += 1

        results.append({
            "id": p_id,
            "lang": lang,
            "category": category,
            "reference": ref,
            "hypothesis": hyp,
            "wer": wer_info["wer"],
            "cer": cer
        })

    overall_wer = round(total_dist / total_words, 4) if total_words > 0 else 0.0
    ru_wer = round(ru_dist / ru_words, 4) if ru_words > 0 else 0.0
    en_wer = round(en_dist / en_words, 4) if en_words > 0 else 0.0
    antonym_err_rate = round(antonym_confusions / antonym_total, 4) if antonym_total > 0 else 0.0

    return {
        "overall_wer": overall_wer,
        "ru_wer": ru_wer,
        "en_wer": en_wer,
        "antonym_confusions": antonym_confusions,
        "antonym_total": antonym_total,
        "antonym_error_rate": antonym_err_rate,
        "details": results
    }

if __name__ == "__main__":
    if len(sys.argv) < 3:
        print("Usage: python evaluate.py <predictions.json> [dataset.json]")
        sys.exit(1)

    preds_file = Path(sys.argv[1])
    dataset_file = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(__file__).parent / "dataset.json"

    eval_result = evaluate_dataset(preds_file, dataset_file)
    print(f"Overall WER: {eval_result['overall_wer'] * 100:.2f}%")
    print(f"RU WER:      {eval_result['ru_wer'] * 100:.2f}%")
    print(f"EN WER:      {eval_result['en_wer'] * 100:.2f}%")
    print(f"Antonym Pair Confusions: {eval_result['antonym_confusions']}/{eval_result['antonym_total']} ({eval_result['antonym_error_rate'] * 100:.1f}%)")
