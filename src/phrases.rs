use std::hash::{BuildHasher, RandomState};

// None of these may contain a voice command, because the microphone can hear them.
pub const FALLING_ASLEEP: &[&str] = &[
    "Good night.",
    "Okay, standing by.",
    "I'll be here when you need me.",
    "All right, talk to you later.",
    "Going quiet.",
    "Okay, signing off for now.",
    "Understood. No longer listening.",
    "See you soon.",
];
pub const WAKING_UP: &[&str] = &[
    "I'm listening.",
    "Ready when you are.",
    "Hello. What can I do for you?",
    "Okay, go ahead.",
    "I'm here. What's on your mind?",
    "Good to go.",
    "Back with you.",
    "Hi. Where shall we start?",
];

/// Deals phrases in random order, repeating none until all of them have been used.
pub struct Deck {
    phrases: &'static [&'static str],
    remaining: Vec<&'static str>,
}

impl Deck {
    pub fn new(phrases: &'static [&'static str]) -> Self {
        Self {
            phrases,
            remaining: phrases.to_vec(),
        }
    }

    pub fn draw(&mut self) -> &'static str {
        // Every `RandomState` is seeded differently, which is random enough here.
        let random = RandomState::new().hash_one(()) as usize;
        let phrase = self.remaining.swap_remove(random % self.remaining.len());
        if self.remaining.is_empty() {
            // Leaving out the last one keeps it from being dealt twice in a row.
            self.remaining = self.phrases.to_vec();
            self.remaining.retain(|other| *other != phrase);
        }
        phrase
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::command;

    #[test]
    fn uses_every_phrase_before_repeating_any() {
        let mut deck = Deck::new(WAKING_UP);
        let first: Vec<_> = WAKING_UP.iter().map(|_| deck.draw()).collect();
        assert_eq!(first.iter().collect::<HashSet<_>>().len(), WAKING_UP.len());
        assert_ne!(first.last(), Some(&deck.draw()));
    }

    #[test]
    fn phrases_are_short_and_are_not_commands() {
        for phrase in FALLING_ASLEEP.iter().chain(WAKING_UP) {
            assert!(phrase.split_whitespace().count() <= 9, "{phrase}");
            assert_eq!(command::parse(phrase), None, "{phrase}");
            assert_eq!(command::parse_ending(phrase), None, "{phrase}");
        }
    }
}
