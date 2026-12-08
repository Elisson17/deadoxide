//! `zombie.profanity`: profanity filter, phonetic normalizer, and locale tables
//! (all 6 classes: `ProfanityFilter`, `Phonizer`, `Locale`, `LocaleEnglish`,
//! `LocaleGerman`, `LocaleChinese`).
use std::collections::HashSet;

/// zombie.profanity.Phonizer
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phonizer {
    pub name: String,
    pub pattern: String,
}

impl Phonizer {
    /// zombie.profanity.Phonizer.getName
    pub fn get_name(&self) -> &str {
        &self.name
    }
}

/// Supported profanity locales (`zombie.profanity.locales.*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProfanityLocaleKind {
    /// zombie.profanity.locales.LocaleEnglish
    English,
    /// zombie.profanity.locales.LocaleGerman
    German,
    /// zombie.profanity.locales.LocaleChinese
    Chinese,
}

/// zombie.profanity.locales.Locale
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locale {
    pub kind: ProfanityLocaleKind,
    pub id: String,
    pub bad_words: HashSet<String>,
    pub whitelist: HashSet<String>,
    pub phonizers: Vec<Phonizer>,
}

impl Locale {
    pub fn new(kind: ProfanityLocaleKind, id: impl Into<String>) -> Self {
        Self {
            kind,
            id: id.into(),
            bad_words: HashSet::new(),
            whitelist: HashSet::new(),
            phonizers: Vec::new(),
        }
    }

    /// zombie.profanity.locales.Locale.getID
    pub fn get_id(&self) -> &str {
        &self.id
    }

    /// zombie.profanity.locales.Locale.isWhiteListedWord
    pub fn is_whitelisted_word(&self, word: &str) -> bool {
        self.whitelist.contains(&word.to_ascii_lowercase())
    }

    /// zombie.profanity.locales.Locale.filterWord
    pub fn filter_word(&self, word: &str) -> String {
        let lower = word.to_ascii_lowercase();
        if !self.whitelist.contains(&lower) && self.bad_words.contains(&lower) {
            "*".repeat(word.chars().count())
        } else {
            word.to_owned()
        }
    }
}

/// zombie.profanity.ProfanityFilter
#[derive(Clone, Debug)]
pub struct ProfanityFilter {
    pub enabled: bool,
    pub locale: Locale,
}

impl Default for ProfanityFilter {
    fn default() -> Self {
        Self {
            enabled: true,
            locale: Locale::new(ProfanityLocaleKind::English, "EN"),
        }
    }
}

impl ProfanityFilter {
    /// zombie.profanity.ProfanityFilter.enable
    pub fn enable(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// zombie.profanity.ProfanityFilter.isEnabled
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// zombie.profanity.ProfanityFilter.filterString
    pub fn filter_string(&self, input: &str) -> String {
        if !self.enabled {
            return input.to_owned();
        }
        input
            .split(' ')
            .map(|w| self.locale.filter_word(w))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profanity_filter_masks_and_respects_whitelist() {
        let mut pf = ProfanityFilter::default();
        pf.locale.bad_words.insert("badword".into());
        pf.locale.whitelist.insert("safe".into());
        assert_eq!(pf.filter_string("hello badword safe"), "hello ******* safe");
        pf.enable(false);
        assert_eq!(pf.filter_string("hello badword"), "hello badword");
    }
}
