// src-tauri/src/jarvis/teacher/fsrs.rs
// Реализация современного алгоритма интервального повторения FSRS v4.5 (Free Spaced Repetition Scheduler)
// Обеспечивает математически оптимальное планирование повторения карточек на основе стабильности памяти.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardState {
    New = 0,
    Learning = 1,
    Review = 2,
    Relearning = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rating {
    Again = 1,
    Hard = 2,
    Good = 3,
    Easy = 4,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FSRSCard {
    pub id: String,
    pub word: String,
    pub translation: String,
    pub definition: String,
    pub example: String,
    pub tags: Vec<String>,
    // FSRS State Metrics
    pub state: CardState,
    pub stability: f64,
    pub difficulty: f64,
    pub reps: u32,
    pub lapses: u32,
    pub elapsed_days: u32,
    pub scheduled_days: u32,
    pub last_review_timestamp: i64, // Unix timestamp (seconds)
    pub due_timestamp: i64,         // Unix timestamp (seconds)
}

impl FSRSCard {
    pub fn new(id: String, word: String, translation: String, definition: String, example: String) -> Self {
        let now = chrono_now_seconds();
        Self {
            id,
            word,
            translation,
            definition,
            example,
            tags: Vec::new(),
            state: CardState::New,
            stability: 0.0,
            difficulty: 0.0,
            reps: 0,
            lapses: 0,
            elapsed_days: 0,
            scheduled_days: 0,
            last_review_timestamp: now,
            due_timestamp: now,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FSRSParameters {
    pub request_retention: f64, // Default: 0.90 (90% recall target)
    pub maximum_interval: u32,  // Default: 36500 days
    pub weights: [f64; 17],
}

impl Default for FSRSParameters {
    fn default() -> Self {
        Self {
            request_retention: 0.90,
            maximum_interval: 36500,
            weights: [
                0.40255, 1.18385, 3.173, 15.69105, 7.1949, 0.5345, 1.4604, 0.0046, 1.54575,
                0.1192, 1.01925, 1.9395, 0.11, 0.29605, 2.2698, 0.2315, 2.9898,
            ],
        }
    }
}

pub struct FSRSScheduler {
    pub params: FSRSParameters,
}

impl Default for FSRSScheduler {
    fn default() -> Self {
        Self::new(FSRSParameters::default())
    }
}

impl FSRSScheduler {
    pub fn new(params: FSRSParameters) -> Self {
        Self { params }
    }

    /// Retrievability $R(t, S) = (1 + factor * t / S)^{-0.5}$
    pub fn retrievability(&self, elapsed_days: f64, stability: f64) -> f64 {
        if stability <= 0.0 {
            return 0.0;
        }
        let factor = 19.0 / 81.0;
        (1.0 + factor * (elapsed_days / stability)).powf(-0.5)
    }

    /// Initial Stability $S_0(rating)$
    fn init_stability(&self, rating: Rating) -> f64 {
        let idx = (rating as usize).saturating_sub(1);
        self.params.weights[idx].max(0.1)
    }

    /// Initial Difficulty $D_0(rating)$ clamped to [1.0, 10.0]
    fn init_difficulty(&self, rating: Rating) -> f64 {
        let w = &self.params.weights;
        let r = rating as i32 as f64;
        let d = w[4] - (r - 3.0) * w[5];
        d.clamp(1.0, 10.0)
    }

    /// Next Difficulty with mean reversion
    fn next_difficulty(&self, d: f64, rating: Rating) -> f64 {
        let w = &self.params.weights;
        let r = rating as i32 as f64;
        let next_d = d - w[6] * (r - 3.0);
        let mean_reversion = w[7] * self.init_difficulty(Rating::Good) + (1.0 - w[7]) * next_d;
        mean_reversion.clamp(1.0, 10.0)
    }

    /// Stability after successful recall (Rating >= Hard)
    fn next_recall_stability(&self, d: f64, s: f64, r: f64, rating: Rating) -> f64 {
        let w = &self.params.weights;
        let hard_penalty = if rating == Rating::Hard { w[15] } else { 1.0 };
        let easy_bonus = if rating == Rating::Easy { w[16] } else { 1.0 };

        let inc = 1.0
            + (11.0 - d)
                * s.powf(-w[9])
                * (((1.0 - r) * w[10]).exp() - 1.0)
                * w[8].exp()
                * hard_penalty
                * easy_bonus;

        s * inc
    }

    /// Stability after lapse (Rating == Again)
    fn next_forget_stability(&self, d: f64, s: f64, r: f64) -> f64 {
        let w = &self.params.weights;
        let next_s = w[11]
            * d.powf(-w[12])
            * ((s + 1.0).powf(w[13]) - 1.0)
            * (((1.0 - r) * w[14]).exp());
        next_s.clamp(0.1, s)
    }

    /// Calculate next interval in days based on desired retrievability
    pub fn next_interval(&self, stability: f64) -> u32 {
        if stability <= 0.0 {
            return 1;
        }
        let factor = 19.0 / 81.0;
        let target_r = self.params.request_retention;
        let interval = (stability / factor) * (target_r.powf(-2.0) - 1.0);
        let rounded = interval.round() as u32;
        rounded.clamp(1, self.params.maximum_interval)
    }

    /// Process review for a card
    pub fn review(&self, mut card: FSRSCard, rating: Rating, now_timestamp: i64) -> FSRSCard {
        let elapsed_days = if card.state == CardState::New {
            0
        } else {
            let diff_sec = (now_timestamp - card.last_review_timestamp).max(0);
            (diff_sec / 86400) as u32
        };

        card.elapsed_days = elapsed_days;
        card.last_review_timestamp = now_timestamp;
        card.reps += 1;

        match card.state {
            CardState::New => {
                card.difficulty = self.init_difficulty(rating);
                card.stability = self.init_stability(rating);
                match rating {
                    Rating::Again => {
                        card.state = CardState::Learning;
                        card.scheduled_days = 0; // Due immediately / 5 mins
                        card.due_timestamp = now_timestamp + 300;
                    }
                    Rating::Hard => {
                        card.state = CardState::Learning;
                        card.scheduled_days = 1;
                        card.due_timestamp = now_timestamp + 86400;
                    }
                    Rating::Good => {
                        card.state = CardState::Learning;
                        let days = self.next_interval(card.stability).max(1);
                        card.scheduled_days = days;
                        card.due_timestamp = now_timestamp + (days as i64 * 86400);
                    }
                    Rating::Easy => {
                        card.state = CardState::Review;
                        let days = self.next_interval(card.stability).max(3);
                        card.scheduled_days = days;
                        card.due_timestamp = now_timestamp + (days as i64 * 86400);
                    }
                }
            }
            CardState::Learning | CardState::Relearning => {
                card.difficulty = self.next_difficulty(card.difficulty, rating);
                match rating {
                    Rating::Again => {
                        card.scheduled_days = 0;
                        card.due_timestamp = now_timestamp + 300;
                    }
                    Rating::Hard => {
                        card.scheduled_days = 1;
                        card.due_timestamp = now_timestamp + 86400;
                    }
                    Rating::Good => {
                        card.state = CardState::Review;
                        let days = self.next_interval(card.stability).max(1);
                        card.scheduled_days = days;
                        card.due_timestamp = now_timestamp + (days as i64 * 86400);
                    }
                    Rating::Easy => {
                        card.state = CardState::Review;
                        let days = self.next_interval(card.stability * 1.3).max(3);
                        card.scheduled_days = days;
                        card.due_timestamp = now_timestamp + (days as i64 * 86400);
                    }
                }
            }
            CardState::Review => {
                let r = self.retrievability(elapsed_days as f64, card.stability);
                if rating == Rating::Again {
                    card.lapses += 1;
                    card.state = CardState::Relearning;
                    card.stability = self.next_forget_stability(card.difficulty, card.stability, r);
                    card.difficulty = self.next_difficulty(card.difficulty, rating);
                    card.scheduled_days = 0;
                    card.due_timestamp = now_timestamp + 300;
                } else {
                    card.stability = self.next_recall_stability(card.difficulty, card.stability, r, rating);
                    card.difficulty = self.next_difficulty(card.difficulty, rating);
                    let days = self.next_interval(card.stability).max(1);
                    card.scheduled_days = days;
                    card.due_timestamp = now_timestamp + (days as i64 * 86400);
                }
            }
        }

        card
    }
}

pub fn chrono_now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fsrs_initial_state() {
        let card = FSRSCard::new(
            "1".into(),
            "resilient".into(),
            "устойчивый, жизнестойкий".into(),
            "able to withstand or recover quickly from difficult conditions".into(),
            "The local economy proved remarkably resilient.".into(),
        );
        assert_eq!(card.state, CardState::New);
        assert_eq!(card.reps, 0);
        assert_eq!(card.lapses, 0);
    }

    #[test]
    fn test_fsrs_good_review_flow() {
        let scheduler = FSRSScheduler::default();
        let card = FSRSCard::new("1".into(), "ubiquitous".into(), "вездесущий".into(), "".into(), "".into());
        let now = 1700000000;

        // First review: Good
        let reviewed = scheduler.review(card, Rating::Good, now);
        assert!(reviewed.stability > 0.0);
        assert!(reviewed.difficulty > 1.0);
        assert_eq!(reviewed.reps, 1);
        assert!(reviewed.scheduled_days >= 1);

        // Second review after 2 days: Good
        let reviewed_2 = scheduler.review(reviewed, Rating::Good, now + 2 * 86400);
        assert_eq!(reviewed_2.state, CardState::Review);
        assert!(reviewed_2.stability > 1.0);
        assert_eq!(reviewed_2.reps, 2);
    }

    #[test]
    fn test_fsrs_again_review_lapse() {
        let scheduler = FSRSScheduler::default();
        let mut card = FSRSCard::new("2".into(), "tenacious".into(), "упорный".into(), "".into(), "".into());
        card.state = CardState::Review;
        card.stability = 10.0;
        card.difficulty = 5.0;

        let now = 1700000000;
        let lapsed = scheduler.review(card, Rating::Again, now);
        assert_eq!(lapsed.state, CardState::Relearning);
        assert_eq!(lapsed.lapses, 1);
        assert!(lapsed.due_timestamp <= now + 300);
    }
}
