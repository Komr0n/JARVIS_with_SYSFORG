// src-tauri/src/voice/hallucinations.rs
// Hallucination and silence filter for Whisper and local ASR engines.
// Discards typical hallucinations generated on background noise, breathing, or silence.

use once_cell::sync::Lazy;
use std::collections::HashSet;

static HALLUCINATION_PHRASES: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut s = HashSet::new();
    // Russian Whisper silence/credits hallucinations
    s.insert("спасибо за просмотр");
    s.insert("спасибо за просмотр!");
    s.insert("спасибо за просмотр.");
    s.insert("спасибо за внимание");
    s.insert("спасибо за внимание!");
    s.insert("спасибо за внимание.");
    s.insert("продолжение следует");
    s.insert("продолжение следует...");
    s.insert("субтитры");
    s.insert("субтитры сделал");
    s.insert("редактор субтитров");
    s.insert("до скорой встречи");
    s.insert("всем пока");
    s.insert("подписывайтесь на канал");
    s.insert("ставьте лайки");
    s.insert("ставьте лайк");
    s.insert("колокольчик");
    s.insert("конец фильма");
    s.insert("музыка");
    s.insert("[музыка]");
    s.insert("(музыка)");
    s.insert("аплодисменты");
    s.insert("[аплодисменты]");
    s.insert("тишина");
    s.insert("вздох");

    // English Whisper silence/credits hallucinations
    s.insert("thank you");
    s.insert("thank you.");
    s.insert("thank you!");
    s.insert("thank you for watching");
    s.insert("thank you for watching.");
    s.insert("thank you for watching!");
    s.insert("thanks for watching");
    s.insert("thanks for watching.");
    s.insert("thanks for watching!");
    s.insert("subscribe");
    s.insert("subscribe to my channel");
    s.insert("like and subscribe");
    s.insert("subtitles by");
    s.insert("subtitles created by");
    s.insert("you're welcome");
    s.insert("bye");
    s.insert("bye.");
    s.insert("goodbye");
    s.insert("see you next time");
    s.insert("music");
    s.insert("[music]");
    s.insert("(music)");
    s.insert("applause");
    s.insert("[applause]");
    s.insert("silence");
    s.insert("cough");
    s.insert("sigh");
    s
});

/// Check if a transcript text is a Whisper hallucination on noise/silence
pub fn is_hallucination(raw_text: &str) -> bool {
    let text = raw_text.trim();
    if text.is_empty() {
        return true;
    }

    // Filter out purely punctuation / single special character strings
    let alphabetic_count = text.chars().filter(|c| c.is_alphanumeric()).count();
    if alphabetic_count < 2 {
        return true;
    }

    let lower = text.to_lowercase();
    let cleaned = lower.trim_matches(|c: char| !c.is_alphanumeric() && c != ' ');

    if HALLUCINATION_PHRASES.contains(lower.as_str()) || HALLUCINATION_PHRASES.contains(cleaned) {
        return true;
    }

    // Check repetitive token hallucination pattern (e.g. "you you you you you")
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    if words.len() >= 4 {
        let first = words[0];
        if words.iter().all(|w| *w == first) {
            return true;
        }
    }

    false
}

/// Filter and clean transcript text. Returns None if text is hallucination or empty.
pub fn clean_transcript(raw_text: &str) -> Option<String> {
    if is_hallucination(raw_text) {
        None
    } else {
        let trimmed = raw_text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hallucination_detection() {
        assert!(is_hallucination(""));
        assert!(is_hallucination("   "));
        assert!(is_hallucination("."));
        assert!(is_hallucination("..."));
        assert!(is_hallucination("Thank you."));
        assert!(is_hallucination("Thanks for watching!"));
        assert!(is_hallucination("Спасибо за просмотр."));
        assert!(is_hallucination("редактор субтитров"));
        assert!(is_hallucination("[музыка]"));
        assert!(is_hallucination("да да да да да"));

        // Valid commands must NOT be hallucinations
        assert!(!is_hallucination("открой калькулятор"));
        assert!(!is_hallucination("закрой блокнот"));
        assert!(!is_hallucination("open terminal"));
        assert!(!is_hallucination("show cpu usage"));
    }
}
