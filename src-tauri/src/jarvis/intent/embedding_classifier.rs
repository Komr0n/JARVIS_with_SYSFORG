use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use super::phrase_registry::PhraseRegistry;
use super::slot_extractor::extract_slots;
use fastembed::{EmbeddingModel, TextInitOptions, TextEmbedding};
use once_cell::sync::OnceCell;
use std::sync::Mutex;

static MODEL: OnceCell<Mutex<TextEmbedding>> = OnceCell::new();

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct IntentVector {
    pub skill_id: String,
    pub vector: Vec<f32>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct IntentMatch {
    pub skill_id: String,
    pub confidence: f32,
    pub extracted_slots: HashMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionPolarity {
    Neutral,
    Positive, // Open, launch, start, enable, increase, unmute
    Negative, // Close, stop, kill, disable, decrease, mute
}

/// Detect action polarity in user phrases or registered patterns.
/// Prevents antonym confusion (e.g. "открой" vs "закрой", "mute" vs "unmute").
pub fn detect_action_polarity(text: &str) -> ActionPolarity {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
        .collect();

    let negative_stems = [
        "закрой", "закрыть", "закрывай", "закройте",
        "выключи", "выключить", "выключай", "выключите",
        "останови", "остановить", "останавливай",
        "прибей", "убей", "выруби", "вырубить",
        "заверши", "завершить", "завершай",
        "убавь", "уменьши", "снизь", "потише",
        "заглуши", "стоп",
        "close", "kill", "stop", "quit", "exit",
        "disable", "off", "lower", "decrease", "mute",
        "shut", "shutdown", "terminate",
    ];

    let positive_stems = [
        "открой", "открыть", "открывай", "откройте",
        "запусти", "запустить", "запускай", "запустите",
        "включи", "включить", "включай", "включите",
        "прибавь", "увеличь", "погромче",
        "вруби", "врубить", "стартуй", "размуть",
        "open", "launch", "start", "enable",
        "on", "increase", "raise", "unmute", "run",
    ];

    let mut has_negation = false;
    for &w in &words {
        if w == "не" || w == "don't" || w == "dont" || w == "not" {
            has_negation = true;
            continue;
        }
        for neg in &negative_stems {
            if w == *neg || w.starts_with(neg) {
                return ActionPolarity::Negative;
            }
        }
        for pos in &positive_stems {
            if w == *pos || w.starts_with(pos) {
                if has_negation {
                    return ActionPolarity::Negative;
                }
                return ActionPolarity::Positive;
            }
        }
    }

    ActionPolarity::Neutral
}

/// Infer inherent action polarity from skill ID naming convention
pub fn infer_skill_polarity(skill_id: &str) -> ActionPolarity {
    let lower = skill_id.to_lowercase();
    if lower.contains("close") || lower.contains("kill") || lower.contains("stop") || lower.contains("mute") {
        ActionPolarity::Negative
    } else if lower.contains("open") || lower.contains("launch") || lower.contains("start") || lower.contains("unmute") {
        ActionPolarity::Positive
    } else {
        ActionPolarity::Neutral
    }
}

/// Locate existing FastEmbed cache or pick a stable user cache directory.
fn resolve_fastembed_cache_dir() -> Option<std::path::PathBuf> {
    if let Ok(cwd) = std::env::current_dir() {
        let local = cwd.join(".fastembed_cache");
        if local.is_dir() {
            return Some(local);
        }
        if let Some(parent) = cwd.parent() {
            let parent_local = parent.join(".fastembed_cache");
            if parent_local.is_dir() {
                return Some(parent_local);
            }
            let src_tauri_local = parent.join("src-tauri").join(".fastembed_cache");
            if src_tauri_local.is_dir() {
                return Some(src_tauri_local);
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let exe_cache = dir.join(".fastembed_cache");
            if exe_cache.is_dir() {
                return Some(exe_cache);
            }
        }
    }
    dirs::cache_dir().map(|d| d.join("sysforge").join("fastembed_cache"))
}

/// Initialize FastEmbed ONNX model with MultilingualE5Small
pub fn get_or_init_model() -> Option<&'static Mutex<TextEmbedding>> {
    // The multilingual encoder is large. Use the lightweight matcher unless
    // neural intent matching was explicitly requested at process startup.
    if std::env::var("SYSFORGE_NEURAL_INTENTS").as_deref() != Ok("1") {
        return None;
    }
    MODEL.get_or_try_init(|| {
        let mut opts = TextInitOptions::new(EmbeddingModel::MultilingualE5Small)
            .with_show_download_progress(true);
        if let Some(cache_dir) = resolve_fastembed_cache_dir() {
            let _ = std::fs::create_dir_all(&cache_dir);
            opts = opts.with_cache_dir(cache_dir);
        }
        TextEmbedding::try_new(opts)
            .map(Mutex::new)
            .map_err(|e| format!("FastEmbed init error: {}", e))
    }).ok()
}

/// Check if the neural embedding model is currently initialized.
pub fn is_neural_model_loaded() -> bool {
    MODEL.get().is_some()
}

/// Compute cosine similarity between two float vectors
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0f32;
    let mut norm_a = 0.0f32;
    let mut norm_b = 0.0f32;

    for (x, y) in a.iter().zip(b.iter()) {
        dot += x * y;
        norm_a += x * x;
        norm_b += y * y;
    }

    let denom = norm_a.sqrt() * norm_b.sqrt();
    if denom > 0.0 {
        dot / denom
    } else {
        0.0
    }
}

/// Generate semantic embedding vector using FastEmbed or fallback to n-gram hashing.
/// `is_query` controls E5 prefixing ("query: " vs "passage: ") for MultilingualE5Small accuracy.
pub fn embed_text_with_role(text: &str, is_query: bool) -> (Vec<f32>, bool) {
    if let Some(model_mutex) = get_or_init_model() {
        if let Ok(mut model) = model_mutex.lock() {
            let formatted = if is_query {
                format!("query: {}", text.trim())
            } else {
                format!("passage: {}", text.trim())
            };
            if let Ok(embeddings) = model.embed(vec![formatted], None) {
                if let Some(mut first) = embeddings.into_iter().next() {
                    let norm: f32 = first.iter().map(|x| x * x).sum::<f32>().sqrt();
                    if norm > 0.0 {
                        for x in &mut first {
                            *x /= norm;
                        }
                    }
                    return (first, true);
                }
            }
        }
    }

    (embed_fallback_ngram(text), false)
}

/// Generate semantic embedding vector using FastEmbed or fallback to n-gram hashing
pub fn embed_text(text: &str) -> Vec<f32> {
    embed_text_with_role(text, false).0
}

fn embed_fallback_ngram(text: &str) -> Vec<f32> {
    // Fallback n-gram hash vector (256-dim)
    const DIM: usize = 256;
    let mut vec = vec![0.0f32; DIM];
    let lower = text.to_lowercase();
    let chars: Vec<char> = lower.chars().collect();

    if chars.is_empty() {
        return vec;
    }

    for n in 1..=3 {
        for window in chars.windows(n) {
            let mut h = 0u64;
            for &c in window {
                h = h.wrapping_mul(31).wrapping_add(c as u64);
            }
            let idx = (h as usize) % DIM;
            vec[idx] += 1.0;
        }
    }

    for word in lower.split_whitespace() {
        let mut h = 5381u64;
        for b in word.bytes() {
            h = ((h << 5).wrapping_add(h)).wrapping_add(b as u64);
        }
        let idx = (h as usize) % DIM;
        vec[idx] += 2.0;
    }

    let norm: f32 = vec.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        for x in &mut vec {
            *x /= norm;
        }
    }

    vec
}

/// Match input text against the phrase registry using cosine similarity,
/// slot extraction, and action polarity contradiction rejection.
pub fn match_intent(
    input: &str,
    registry: &PhraseRegistry,
    threshold: f32,
) -> Option<IntentMatch> {
    let cleaned_input = input
        .trim()
        .trim_end_matches(|c: char| matches!(c, '.' | '!' | '?' | ',' | ';' | ':' | '…'))
        .trim();
    if cleaned_input.is_empty() {
        return None;
    }

    // Reject bracketed/truncated ASR noise tokens (e.g. "[му", "[music]", "<|nospeech|>")
    if cleaned_input.starts_with('[') || cleaned_input.starts_with('(') || cleaned_input.contains("<|") {
        return None;
    }
    let alnum_count = cleaned_input.chars().filter(|c| c.is_alphanumeric()).count();
    if alnum_count < 3 {
        return None;
    }

    let lower_input = cleaned_input.to_lowercase();
    let conversational_exact = [
        "привет", "здравствуй", "здравствуйте", "как дела", "расскажи",
        "анекдот", "шутка", "шутку", "история", "историю",
        "кто ты", "спасибо", "благодарю", "хай", "салам",
        "hello", "hi", "hey", "how are you", "joke", "thanks", "thank you",
    ];
    let has_system_verb = detect_action_polarity(&lower_input) != ActionPolarity::Neutral;
    if !has_system_verb
        && conversational_exact.iter().any(|c| {
            lower_input == *c
                || lower_input.starts_with(&format!("{} ", c))
                || lower_input.contains(&format!(" {} ", c))
                || lower_input.ends_with(&format!(" {}", c))
        })
    {
        // Conversational input must be handled by LLM, not system skills
        return None;
    }

    let (input_embedding, input_is_neural) = embed_text_with_role(cleaned_input, true);
    let fallback_embedding = if input_is_neural {
        Some(embed_fallback_ngram(cleaned_input))
    } else {
        None
    };
    let input_polarity = detect_action_polarity(cleaned_input);

    // Track best score per skill for relative margin calibration (prevents E5 anisotropy false positives)
    let mut skill_scores: HashMap<String, (f32, bool)> = HashMap::new();
    let in_words: Vec<&str> = lower_input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 4)
        .collect();

    for (skill_id, phrase_embeddings) in registry.iter() {
        let skill_polarity = infer_skill_polarity(skill_id);

        // Disallow matching if overall skill polarity contradicts input polarity
        if (input_polarity == ActionPolarity::Positive && skill_polarity == ActionPolarity::Negative)
            || (input_polarity == ActionPolarity::Negative && skill_polarity == ActionPolarity::Positive)
        {
            continue;
        }

        for pe in phrase_embeddings {
            let phrase_polarity = detect_action_polarity(&pe.phrase);

            // Disallow matching if registered phrase polarity contradicts input polarity
            if (input_polarity == ActionPolarity::Positive && phrase_polarity == ActionPolarity::Negative)
                || (input_polarity == ActionPolarity::Negative && phrase_polarity == ActionPolarity::Positive)
            {
                continue;
            }

            let phrase_lower = pe.phrase.to_lowercase();
            let phrase_words: Vec<&str> = phrase_lower
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| w.chars().count() >= 4)
                .collect();
            let has_stem_overlap = in_words.iter().any(|iw| {
                let iw_stem: String = iw.chars().take(4).collect();
                phrase_words.iter().any(|pw| {
                    let pw_stem: String = pw.chars().take(4).collect();
                    iw_stem == pw_stem || iw.contains(pw) || pw.contains(iw)
                })
            });

            // Pick matching vector space if neural model initialized after fallback indexing
            let use_neural = input_is_neural && pe.is_neural && input_embedding.len() == pe.vector.len();
            let sim = if use_neural {
                cosine_similarity(&input_embedding, &pe.vector)
            } else if !pe.is_neural {
                // In fallback n-gram mode, require content token overlap to prevent false positive collisions
                if !has_stem_overlap {
                    continue;
                }
                let q = fallback_embedding.as_deref().unwrap_or(&input_embedding);
                cosine_similarity(q, &pe.vector)
            } else {
                continue;
            };

            let entry = skill_scores.entry(skill_id.clone()).or_insert((0.0, false));
            if sim > entry.0 {
                *entry = (sim, has_stem_overlap);
            }
        }
    }

    // Rank skills to compute relative margin (top - runner_up)
    let mut ranked: Vec<(String, f32, bool)> = skill_scores
        .into_iter()
        .map(|(id, (score, overlap))| (id, score, overlap))
        .collect();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    if let Some((skill_id, confidence, has_overlap)) = ranked.first().cloned() {
        let runner_up = ranked.get(1).map(|r| r.1).unwrap_or(0.0);
        let margin = confidence - runner_up;

        // Calibrated acceptance for anisotropic multilingual-e5-small:
        // - Must meet caller threshold
        // - If neural and no stem overlap, demand BOTH high similarity (>= 0.88) AND clear margin (>= 0.03)
        // - If neural with stem overlap, allow margin >= 0.015 (or single skill)
        let accepted = if input_is_neural {
            if has_overlap {
                confidence >= threshold && (ranked.len() == 1 || margin >= 0.015 || confidence >= 0.94)
            } else {
                confidence >= threshold.max(0.88) && (ranked.len() == 1 || margin >= 0.03)
            }
        } else {
            confidence >= threshold
        };

        if accepted {
            let slot_schemas = registry.get_slot_schema(&skill_id);
            let extracted_slots = extract_slots(cleaned_input, &slot_schemas);
            return Some(IntentMatch {
                skill_id,
                confidence,
                extracted_slots,
            });
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_action_polarity_detection() {
        assert_eq!(detect_action_polarity("открой калькулятор"), ActionPolarity::Positive);
        assert_eq!(detect_action_polarity("закрой калькулятор"), ActionPolarity::Negative);
        assert_eq!(detect_action_polarity("запусти блокнот"), ActionPolarity::Positive);
        assert_eq!(detect_action_polarity("убей процесс chrome"), ActionPolarity::Negative);
        assert_eq!(detect_action_polarity("open browser"), ActionPolarity::Positive);
        assert_eq!(detect_action_polarity("close browser"), ActionPolarity::Negative);
        assert_eq!(detect_action_polarity("какой сейчас пинг"), ActionPolarity::Neutral);
        assert_eq!(detect_action_polarity("не открывай браузер"), ActionPolarity::Negative);
    }

    #[test]
    fn test_antonym_rejection_in_match_intent() {
        let mut reg = PhraseRegistry::new();
        let open_phrase = "открой калькулятор".to_string();
        let open_vec = embed_text(&open_phrase);
        reg.insert_phrase("builtin-open-calc", open_phrase, open_vec);

        // "открой калькулятор" must match builtin-open-calc
        let match_open = match_intent("открой калькулятор", &reg, 0.7);
        assert!(match_open.is_some());
        assert_eq!(match_open.unwrap().skill_id, "builtin-open-calc");

        // "закрой калькулятор" must NEVER match builtin-open-calc despite high vector similarity!
        let match_close = match_intent("закрой калькулятор", &reg, 0.7);
        assert!(
            match_close.is_none(),
            "Antonym confusion detected: 'закрой калькулятор' falsely matched open skill!"
        );

        // Truncated Whisper bracket hallucinations and unrelated jokes must NEVER match system skills
        assert!(match_intent("[му", &reg, 0.7).is_none());
        assert!(match_intent("[музыка]", &reg, 0.7).is_none());
        assert!(match_intent("расскажи смешную историю", &reg, 0.7).is_none());
    }

    #[test]
    fn test_antonym_both_skills_present() {
        let mut reg = PhraseRegistry::new();
        let open_phrase = "open calculator".to_string();
        reg.insert_phrase("app_open", open_phrase.clone(), embed_text(&open_phrase));

        let close_phrase = "close calculator".to_string();
        reg.insert_phrase("app_close", close_phrase.clone(), embed_text(&close_phrase));

        let match_open = match_intent("open calculator", &reg, 0.7).expect("must match open");
        assert_eq!(match_open.skill_id, "app_open");

        let match_close = match_intent("close calculator", &reg, 0.7).expect("must match close");
        assert_eq!(match_close.skill_id, "app_close");
    }
}
