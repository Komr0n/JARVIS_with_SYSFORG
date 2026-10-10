// src-tauri/src/jarvis/teacher/coach.rs
// Модуль разговорной практики английского языка (English Coach):
// 1. Уровни CEFR A1-C2
// 2. Режимы: free_talk, roleplay, interview, read_aloud
// 3. Выделение исправлений (corrections) ОТДЕЛЬНО от диалогового ответа

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CefrLevel {
    A1,
    A2,
    B1,
    B2,
    C1,
    C2,
}

impl CefrLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            CefrLevel::A1 => "A1 (Beginner)",
            CefrLevel::A2 => "A2 (Elementary)",
            CefrLevel::B1 => "B1 (Intermediate)",
            CefrLevel::B2 => "B2 (Upper-Intermediate)",
            CefrLevel::C1 => "C1 (Advanced)",
            CefrLevel::C2 => "C2 (Proficient)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoachMode {
    FreeTalk,
    Roleplay,
    Interview,
    ReadAloud,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorrectionItem {
    pub original: String,
    pub corrected: String,
    pub explanation: String,
    pub error_type: String, // "grammar", "vocabulary", "preposition", "style"
    pub cefr_level: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuggestedVocabularyItem {
    pub word: String,
    pub translation: String,
    pub definition: String,
    pub example: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoachTurnResponse {
    pub reply: String,
    pub corrections: Vec<CorrectionItem>,
    pub suggested_vocabulary: Vec<SuggestedVocabularyItem>,
    pub cefr_assessment: Option<String>,
}

pub struct EnglishCoach;

impl EnglishCoach {
    /// Формирует специализированный системный промпт для LLM,
    /// гарантирующий разделение естественного ответа и карточек исправлений в формате JSON.
    pub fn build_system_prompt(level: CefrLevel, mode: CoachMode, scenario_context: Option<&str>) -> String {
        let mode_desc = match mode {
            CoachMode::FreeTalk => "Friendly casual conversation on everyday topics, hobbies, technology and daily life.",
            CoachMode::Roleplay => "Immersive roleplay scenario (e.g. Airport customs, Restaurant ordering, Hotel check-in, Tech support).",
            CoachMode::Interview => "Job interview simulator with behavioral (STAR method) and technical interview questions.",
            CoachMode::ReadAloud => "Reading and pronunciation comprehension session with discussion of text subtleties.",
        };

        let scenario = scenario_context.unwrap_or("General engaging English dialogue.");

        format!(
r#"You are Jarvis English Coach, a world-class, encouraging native English tutor.
Target User CEFR Level: {}
Mode: {:?} ({})
Context: {}

CRITICAL PEDAGOGICAL INSTRUCTIONS:
1. DIALOGUE FLOW: In your 'reply' field, respond naturally and conversationally in English. DO NOT lecture about errors in the reply text! Keep the conversation fun, warm, and engaging.
2. FEEDBACK CARDS: Separately analyze the user's input for any grammatical mistakes, awkward phrasing, unnatural prepositions, or vocabulary errors. Place them strictly in the 'corrections' array.
3. VOCABULARY ENRICHMENT: Suggest 1-2 advanced, natural idiomatic words or collocations related to the topic in 'suggested_vocabulary' so the user can save them to their FSRS flashcards.
4. Explanations in 'corrections' should be clear, polite, and can include brief Russian hints if clarifying nuanced grammar.

You MUST respond strictly with a valid JSON object adhering to this schema:
{{
  "reply": "Your engaging conversational reply in English",
  "corrections": [
    {{
      "original": "what user said incorrectly",
      "corrected": "how a native speaker would naturally say it",
      "explanation": "concise explanation of why and grammar rule",
      "error_type": "grammar | vocabulary | preposition | style",
      "cefr_level": "A1 | A2 | B1 | B2 | C1 | C2"
    }}
  ],
  "suggested_vocabulary": [
    {{
      "word": "word or idiom",
      "translation": "русский перевод",
      "definition": "English definition",
      "example": "example sentence"
    }}
  ],
  "cefr_assessment": "Optional brief comment on user current fluency level"
}}"#,
            level.as_str(),
            mode,
            mode_desc,
            scenario
        )
    }

    /// Парсинг ответа модели из JSON в структурированный CoachTurnResponse с отказоустойчивостью
    pub fn parse_coach_response(raw: &str) -> CoachTurnResponse {
        // Попытка прямого JSON парсинга
        if let Ok(resp) = serde_json::from_str::<CoachTurnResponse>(raw) {
            return resp;
        }

        // Попытка извлечения JSON из markdown блока ```json ... ```
        if let Some(start) = raw.find('{') {
            if let Some(end) = raw.rfind('}') {
                let slice = &raw[start..=end];
                if let Ok(resp) = serde_json::from_str::<CoachTurnResponse>(slice) {
                    return resp;
                }
            }
        }

        // Fallback если LLM ответила не в JSON
        CoachTurnResponse {
            reply: raw.trim().to_string(),
            corrections: Vec::new(),
            suggested_vocabulary: Vec::new(),
            cefr_assessment: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_system_prompt_generation() {
        let prompt = EnglishCoach::build_system_prompt(CefrLevel::B2, CoachMode::Interview, Some("Software Engineer interview"));
        assert!(prompt.contains("Target User CEFR Level: B2"));
        assert!(prompt.contains("Interview"));
        assert!(prompt.contains("Software Engineer interview"));
        assert!(prompt.contains("corrections"));
    }

    #[test]
    fn test_parse_valid_coach_json() {
        let json_str = r#"{
            "reply": "That's fantastic! What tech stack do you enjoy working with most?",
            "corrections": [
                {
                    "original": "I am work in IT since three years",
                    "corrected": "I have been working in IT for three years",
                    "explanation": "Use Present Perfect Continuous ('have been working') with 'for' to describe ongoing duration.",
                    "error_type": "grammar",
                    "cefr_level": "B1"
                }
            ],
            "suggested_vocabulary": [
                {
                    "word": "proficient",
                    "translation": "опытный, квалифицированный",
                    "definition": "competent or skilled in doing or using something",
                    "example": "She is proficient in Rust and TypeScript."
                }
            ],
            "cefr_assessment": "B1+"
        }"#;

        let parsed = EnglishCoach::parse_coach_response(json_str);
        assert_eq!(parsed.reply, "That's fantastic! What tech stack do you enjoy working with most?");
        assert_eq!(parsed.corrections.len(), 1);
        assert_eq!(parsed.corrections[0].original, "I am work in IT since three years");
        assert_eq!(parsed.suggested_vocabulary.len(), 1);
        assert_eq!(parsed.suggested_vocabulary[0].word, "proficient");
    }
}
