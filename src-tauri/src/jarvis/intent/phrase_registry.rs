use std::collections::HashMap;
use super::slot_extractor::SlotSchema;

#[derive(Clone, Debug)]
pub struct PhraseEmbedding {
    pub phrase: String,
    pub vector: Vec<f32>,
    pub is_neural: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PhraseRegistry {
    pub skills: HashMap<String, Vec<PhraseEmbedding>>,
    pub slots: HashMap<String, HashMap<String, SlotSchema>>,
}

impl PhraseRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert_phrase(
        &mut self,
        skill_id: &str,
        phrase: String,
        vector: Vec<f32>,
    ) {
        let is_neural = vector.len() != 256;
        self.insert_phrase_typed(skill_id, phrase, vector, is_neural);
    }

    pub fn insert_phrase_typed(
        &mut self,
        skill_id: &str,
        phrase: String,
        vector: Vec<f32>,
        is_neural: bool,
    ) {
        let list = self.skills.entry(skill_id.to_string()).or_default();
        let lower = phrase.trim().to_lowercase();
        if let Some(existing) = list.iter_mut().find(|pe| pe.phrase.trim().to_lowercase() == lower) {
            existing.vector = vector;
            existing.is_neural = is_neural;
            return;
        }
        list.push(PhraseEmbedding { phrase, vector, is_neural });
    }

    pub fn replace_skill(
        &mut self,
        skill_id: &str,
        phrases: Vec<PhraseEmbedding>,
        slots: Option<HashMap<String, SlotSchema>>,
    ) {
        if phrases.is_empty() {
            self.skills.remove(skill_id);
            self.slots.remove(skill_id);
            return;
        }
        self.skills.insert(skill_id.to_string(), phrases);
        if let Some(s) = slots {
            self.slots.insert(skill_id.to_string(), s);
        } else {
            self.slots.remove(skill_id);
        }
    }

    pub fn clear(&mut self) {
        self.skills.clear();
        self.slots.clear();
    }

    pub fn register_slots(
        &mut self,
        skill_id: &str,
        slots: HashMap<String, SlotSchema>,
    ) {
        self.slots.insert(skill_id.to_string(), slots);
    }

    pub fn get_slot_schema(&self, skill_id: &str) -> HashMap<String, SlotSchema> {
        self.slots.get(skill_id).cloned().unwrap_or_default()
    }

    pub fn remove_skill(&mut self, skill_id: &str) {
        self.skills.remove(skill_id);
        self.slots.remove(skill_id);
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Vec<PhraseEmbedding>)> {
        self.skills.iter()
    }
}
