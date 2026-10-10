// src-tauri/src/jarvis/teacher/commands.rs
// Tauri IPC команды для модуля Учитель (Teacher): FSRS карточки, English Coach, Research & Learning

use super::coach::{CefrLevel, CoachMode, CoachTurnResponse, EnglishCoach};
use super::deck::{DeckStats, FSRSDeckManager};
use super::fsrs::FSRSCard;
use super::researcher::{CurriculumModule, LessonMaterial, ResearchLearningEngine};

use once_cell::sync::Lazy;
use std::sync::Arc;

static DECK_MANAGER: Lazy<Arc<FSRSDeckManager>> = Lazy::new(|| FSRSDeckManager::new());

#[tauri::command]
pub fn teacher_get_deck_stats() -> Result<DeckStats, String> {
    Ok(DECK_MANAGER.get_stats())
}

#[tauri::command]
pub fn teacher_get_due_cards(limit: Option<usize>) -> Result<Vec<FSRSCard>, String> {
    Ok(DECK_MANAGER.get_due_cards(limit.unwrap_or(20)))
}

#[tauri::command]
pub fn teacher_review_card(card_id: String, rating: u8) -> Result<FSRSCard, String> {
    DECK_MANAGER.review_card(&card_id, rating)
}

#[tauri::command]
pub fn teacher_add_card(
    word: String,
    translation: String,
    definition: String,
    example: String,
) -> Result<FSRSCard, String> {
    DECK_MANAGER.add_card(word, translation, definition, example)
}

#[tauri::command]
pub fn teacher_delete_card(card_id: String) -> Result<(), String> {
    DECK_MANAGER.delete_card(&card_id)
}

#[tauri::command]
pub fn teacher_get_coach_prompt(
    level: String,
    mode: String,
    scenario: Option<String>,
) -> Result<String, String> {
    let cefr = match level.to_lowercase().as_str() {
        "a1" => CefrLevel::A1,
        "a2" => CefrLevel::A2,
        "b1" => CefrLevel::B1,
        "b2" => CefrLevel::B2,
        "c1" => CefrLevel::C1,
        "c2" => CefrLevel::C2,
        _ => CefrLevel::B1,
    };

    let c_mode = match mode.to_lowercase().as_str() {
        "roleplay" => CoachMode::Roleplay,
        "interview" => CoachMode::Interview,
        "read_aloud" => CoachMode::ReadAloud,
        _ => CoachMode::FreeTalk,
    };

    Ok(EnglishCoach::build_system_prompt(cefr, c_mode, scenario.as_deref()))
}

#[tauri::command]
pub fn teacher_parse_coach_response(raw: String) -> Result<CoachTurnResponse, String> {
    Ok(EnglishCoach::parse_coach_response(&raw))
}

#[tauri::command]
pub fn teacher_get_curriculum_prompt(
    topic: String,
    user_goal: String,
    current_level: String,
) -> Result<String, String> {
    Ok(ResearchLearningEngine::build_curriculum_prompt(&topic, &user_goal, &current_level))
}

#[tauri::command]
pub fn teacher_get_lesson_prompt(
    topic: String,
    module: CurriculumModule,
) -> Result<String, String> {
    Ok(ResearchLearningEngine::build_lesson_prompt(&topic, &module))
}

#[tauri::command]
pub fn teacher_save_lesson_note(lesson: LessonMaterial) -> Result<String, String> {
    ResearchLearningEngine::save_lesson_note(&lesson)
}
