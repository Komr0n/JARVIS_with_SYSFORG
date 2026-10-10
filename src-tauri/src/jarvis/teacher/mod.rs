// src-tauri/src/jarvis/teacher/mod.rs
// Модуль «Учитель» (Teacher): FSRS карточки, English Coach, Research & Learning

pub mod coach;
pub mod commands;
pub mod deck;
pub mod fsrs;
pub mod researcher;

pub use coach::*;
pub use commands::*;
pub use deck::*;
pub use fsrs::*;
pub use researcher::*;
