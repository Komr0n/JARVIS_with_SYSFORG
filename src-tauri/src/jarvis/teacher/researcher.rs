// src-tauri/src/jarvis/teacher/researcher.rs
// Исследовательский цикл «Хочу изучить X»:
// 1. Уточнение цели и уровня пользователя (один вопрос)
// 2. Модульный план обучения
// 3. Формирование конспекта со ссылками на источники (локальное сохранение в Markdown)
// 4. Интерактивный проверочный тест (квиз) с разбором
// 5. Автоматическое извлечение терминов в словарь FSRS

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurriculumModule {
    pub module_number: usize,
    pub title: String,
    pub description: String,
    pub key_topics: Vec<String>,
    pub practical_task: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LearningPlan {
    pub topic: String,
    pub user_goal: String,
    pub target_level: String,
    pub modules: Vec<CurriculumModule>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuizQuestion {
    pub id: usize,
    pub question: String,
    pub options: Vec<String>,
    pub correct_option_index: usize,
    pub explanation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LessonMaterial {
    pub topic: String,
    pub module_number: usize,
    pub module_title: String,
    pub summary_markdown: String,
    pub references: Vec<String>,
    pub quiz: Vec<QuizQuestion>,
    pub suggested_flashcards: Vec<(String, String)>, // (term, definition)
    pub saved_filepath: Option<String>,
}

pub struct ResearchLearningEngine;

impl ResearchLearningEngine {
    /// Формирует структурированный промпт для генерации учебного плана
    pub fn build_curriculum_prompt(topic: &str, user_goal: &str, current_level: &str) -> String {
        let mut p = String::new();
        p.push_str("You are Jarvis Learning Architect, a senior educational curriculum designer.\n");
        p.push_str(&format!("Topic to learn: \"{}\"\n", topic));
        p.push_str(&format!("User goal: \"{}\"\n", user_goal));
        p.push_str(&format!("Current knowledge level: \"{}\"\n\n", current_level));
        p.push_str("Create a highly structured, practical, step-by-step curriculum of 3 to 5 modules.\n");
        p.push_str("Output strictly as a valid JSON object adhering to this schema:\n");
        p.push_str("{\n");
        p.push_str(&format!("  \"topic\": \"{}\",\n", topic));
        p.push_str(&format!("  \"user_goal\": \"{}\",\n", user_goal));
        p.push_str("  \"target_level\": \"practical mastery\",\n");
        p.push_str("  \"modules\": [\n");
        p.push_str("    {\n");
        p.push_str("      \"module_number\": 1,\n");
        p.push_str("      \"title\": \"Module Title\",\n");
        p.push_str("      \"description\": \"Short overview of core principles\",\n");
        p.push_str("      \"key_topics\": [\"topic A\", \"topic B\"],\n");
        p.push_str("      \"practical_task\": \"Concrete hands-on mini-project\"\n");
        p.push_str("    }\n");
        p.push_str("  ]\n");
        p.push_str("}\n");
        p
    }

    /// Формирует промпт для генерации подробного урока, конспекта и интерактивного теста
    pub fn build_lesson_prompt(topic: &str, module: &CurriculumModule) -> String {
        let mut p = String::new();
        p.push_str("You are Jarvis Technical Instructor.\n");
        p.push_str(&format!("Topic: \"{}\"\n", topic));
        p.push_str(&format!("Module {}: \"{}\"\n", module.module_number, module.title));
        p.push_str(&format!("Topics to cover: {:?}\n", module.key_topics));
        p.push_str(&format!("Practical task: \"{}\"\n\n", module.practical_task));
        p.push_str("Provide an in-depth, clear technical lesson with:\n");
        p.push_str("1. Structured Markdown explanation with real code/practical examples.\n");
        p.push_str("2. Verified reference links/documentation citations.\n");
        p.push_str("3. A 3-question multiple choice quiz to test understanding.\n");
        p.push_str("4. Key terminology pairs for FSRS spaced repetition flashcards.\n\n");
        p.push_str("Output strictly as a valid JSON object:\n");
        p.push_str("{\n");
        p.push_str(&format!("  \"topic\": \"{}\",\n", topic));
        p.push_str(&format!("  \"module_number\": {},\n", module.module_number));
        p.push_str(&format!("  \"module_title\": \"{}\",\n", module.title));
        p.push_str("  \"summary_markdown\": \"# Detailed Markdown content with code blocks and explanations\",\n");
        p.push_str("  \"references\": [\"https://...\"],\n");
        p.push_str("  \"quiz\": [\n");
        p.push_str("    {\n");
        p.push_str("      \"id\": 1,\n");
        p.push_str("      \"question\": \"Conceptual question\",\n");
        p.push_str("      \"options\": [\"Option A\", \"Option B\", \"Option C\", \"Option D\"],\n");
        p.push_str("      \"correct_option_index\": 0,\n");
        p.push_str("      \"explanation\": \"Why this answer is correct\"\n");
        p.push_str("    }\n");
        p.push_str("  ],\n");
        p.push_str("  \"suggested_flashcards\": [\n");
        p.push_str("    [\"Term\", \"Definition\"]\n");
        p.push_str("  ]\n");
        p.push_str("}\n");
        p
    }

    /// Сохраняет сформированный конспект урока на диск в директорию заметок
    pub fn save_lesson_note(lesson: &LessonMaterial) -> Result<String, String> {
        let base_dir = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("jarvis_notes");

        std::fs::create_dir_all(&base_dir).map_err(|e| e.to_string())?;

        let safe_topic = lesson
            .topic
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect::<String>();

        let filename = format!("{}_module_{}.md", safe_topic, lesson.module_number);
        let path = base_dir.join(filename);

        let mut content = String::new();
        content.push_str(&format!("# {}\n\n", lesson.topic));
        content.push_str(&format!("## Модуль {}: {}\n\n", lesson.module_number, lesson.module_title));
        content.push_str(&lesson.summary_markdown);
        content.push_str("\n\n---\n### Источники и документация:\n");
        for r in &lesson.references {
            content.push_str(&format!("- {}\n", r));
        }

        std::fs::write(&path, content).map_err(|e| e.to_string())?;
        Ok(path.to_string_lossy().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_curriculum_prompt() {
        let prompt = ResearchLearningEngine::build_curriculum_prompt(
            "Rust async and Tokio",
            "Write high performance servers",
            "Intermediate",
        );
        assert!(prompt.contains("Rust async and Tokio"));
        assert!(prompt.contains("Write high performance servers"));
        assert!(prompt.contains("modules"));
    }

    #[test]
    fn test_save_lesson_note() {
        let lesson = LessonMaterial {
            topic: "Rust Ownership".into(),
            module_number: 1,
            module_title: "Memory Safety without Garbage Collection".into(),
            summary_markdown: "Ownership is Rust's most unique feature.".into(),
            references: vec!["https://doc.rust-lang.org/book/ch04-00-understanding-ownership.html".into()],
            quiz: vec![],
            suggested_flashcards: vec![("Move semantics".into(), "Transfer of ownership".into())],
            saved_filepath: None,
        };

        let res = ResearchLearningEngine::save_lesson_note(&lesson);
        assert!(res.is_ok());
        let saved_path = res.unwrap();
        assert!(std::path::Path::new(&saved_path).exists());
    }
}
