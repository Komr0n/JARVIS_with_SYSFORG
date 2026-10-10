// src-tauri/src/jarvis/teacher/deck.rs
// Менеджер колоды карточек FSRS: сохранение, загрузка, выборка карточек на повторение и статистика

use super::fsrs::{chrono_now_seconds, CardState, FSRSCard, FSRSScheduler, Rating};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeckStats {
    pub total_cards: usize,
    pub due_today: usize,
    pub new_cards: usize,
    pub learning_cards: usize,
    pub review_cards: usize,
    pub total_reps: u32,
    pub average_retention_pct: f64,
}

pub struct FSRSDeckManager {
    cards: Mutex<HashMap<String, FSRSCard>>,
    scheduler: FSRSScheduler,
    storage_path: PathBuf,
}

impl FSRSDeckManager {
    pub fn new() -> Arc<Self> {
        let storage_path = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("jarvis-fsrs-cards.json");

        let manager = Arc::new(Self {
            cards: Mutex::new(HashMap::new()),
            scheduler: FSRSScheduler::default(),
            storage_path,
        });

        manager.load_or_seed();
        manager
    }

    fn load_or_seed(&self) {
        if self.storage_path.exists() {
            if let Ok(content) = std::fs::read_to_string(&self.storage_path) {
                if let Ok(loaded) = serde_json::from_str::<Vec<FSRSCard>>(&content) {
                    let mut lock = self.cards.lock().unwrap();
                    for card in loaded {
                        lock.insert(card.id.clone(), card);
                    }
                    return;
                }
            }
        }

        // Starter CEFR seed cards
        let seed_cards = vec![
            (
                "resilient",
                "устойчивый, жизнестойкий",
                "able to withstand or recover quickly from difficult conditions",
                "The system is remarkably resilient to network failures.",
            ),
            (
                "ubiquitous",
                "вездесущий, повсеместный",
                "present, appearing, or found everywhere",
                "Smartphones have become ubiquitous in daily life.",
            ),
            (
                "tenacious",
                "упорный, стойкий",
                "tending to keep a firm hold of something; clinging or adhering closely",
                "She was tenacious in pursuing her engineering goals.",
            ),
            (
                "alleviate",
                "облегчать, смягчать",
                "make (suffering, deficiency, or a problem) less severe",
                "The new policy helped alleviate server memory bottlenecks.",
            ),
            (
                "pragmatic",
                "прагматичный, практичный",
                "dealing with things sensibly and realistically in a practical way",
                "We took a pragmatic approach to system optimization.",
            ),
            (
                "meticulous",
                "дотошный, тщательный",
                "showing great attention to detail; very careful and precise",
                "He was meticulous about code reviews and documentation.",
            ),
        ];

        let mut lock = self.cards.lock().unwrap();
        for (w, tr, def, ex) in seed_cards {
            let id = Uuid::new_v4().to_string();
            let card = FSRSCard::new(id.clone(), w.into(), tr.into(), def.into(), ex.into());
            lock.insert(id, card);
        }
        drop(lock);
        let _ = self.save();
    }

    pub fn save(&self) -> Result<(), String> {
        let lock = self.cards.lock().unwrap();
        let list: Vec<FSRSCard> = lock.values().cloned().collect();
        drop(lock);

        let json = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
        if let Some(parent) = self.storage_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&self.storage_path, json).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn add_card(
        &self,
        word: String,
        translation: String,
        definition: String,
        example: String,
    ) -> Result<FSRSCard, String> {
        let id = Uuid::new_v4().to_string();
        let card = FSRSCard::new(id.clone(), word, translation, definition, example);
        {
            let mut lock = self.cards.lock().unwrap();
            lock.insert(id, card.clone());
        }
        let _ = self.save();
        Ok(card)
    }

    pub fn review_card(&self, card_id: &str, rating_val: u8) -> Result<FSRSCard, String> {
        let rating = match rating_val {
            1 => Rating::Again,
            2 => Rating::Hard,
            3 => Rating::Good,
            4 => Rating::Easy,
            _ => return Err(format!("Некорректная оценка (1..4): {}", rating_val)),
        };

        let now = chrono_now_seconds();
        let updated = {
            let mut lock = self.cards.lock().unwrap();
            let card = lock
                .get(card_id)
                .cloned()
                .ok_or_else(|| format!("Карточка с ID {} не найдена", card_id))?;

            let updated_card = self.scheduler.review(card, rating, now);
            lock.insert(card_id.to_string(), updated_card.clone());
            updated_card
        };

        let _ = self.save();
        Ok(updated)
    }

    pub fn get_due_cards(&self, limit: usize) -> Vec<FSRSCard> {
        let now = chrono_now_seconds();
        let lock = self.cards.lock().unwrap();
        let mut due: Vec<FSRSCard> = lock
            .values()
            .filter(|c| c.due_timestamp <= now || c.state == CardState::New)
            .cloned()
            .collect();

        // Sort: New first, then by earliest due
        due.sort_by(|a, b| {
            if a.state == CardState::New && b.state != CardState::New {
                std::cmp::Ordering::Less
            } else if b.state == CardState::New && a.state != CardState::New {
                std::cmp::Ordering::Greater
            } else {
                a.due_timestamp.cmp(&b.due_timestamp)
            }
        });

        due.truncate(limit);
        due
    }

    pub fn get_stats(&self) -> DeckStats {
        let now = chrono_now_seconds();
        let lock = self.cards.lock().unwrap();
        let total = lock.len();

        let mut due_today = 0;
        let mut new_cards = 0;
        let mut learning_cards = 0;
        let mut review_cards = 0;
        let mut total_reps = 0;
        let mut total_r_sum = 0.0;
        let mut review_count = 0;

        for card in lock.values() {
            total_reps += card.reps;
            match card.state {
                CardState::New => new_cards += 1,
                CardState::Learning | CardState::Relearning => learning_cards += 1,
                CardState::Review => {
                    review_cards += 1;
                    let elapsed = ((now - card.last_review_timestamp).max(0) / 86400) as f64;
                    let r = self.scheduler.retrievability(elapsed, card.stability);
                    total_r_sum += r;
                    review_count += 1;
                }
            }
            if card.due_timestamp <= now || card.state == CardState::New {
                due_today += 1;
            }
        }

        let avg_retention = if review_count > 0 {
            (total_r_sum / review_count as f64) * 100.0
        } else {
            90.0
        };

        DeckStats {
            total_cards: total,
            due_today,
            new_cards,
            learning_cards,
            review_cards,
            total_reps,
            average_retention_pct: (avg_retention * 10.0).round() / 10.0,
        }
    }

    pub fn delete_card(&self, card_id: &str) -> Result<(), String> {
        {
            let mut lock = self.cards.lock().unwrap();
            lock.remove(card_id);
        }
        let _ = self.save();
        Ok(())
    }
}
