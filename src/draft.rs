use crate::command;

/// What the user has said but not sent yet.
#[derive(Default)]
pub struct Draft {
    text: String,
}

impl Draft {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn clear(&mut self) {
        self.text.clear();
    }

    /// Returns everything said so far, to be sent.
    pub fn take(&mut self) -> Option<String> {
        let text = std::mem::take(&mut self.text);
        (!text.is_empty()).then_some(text)
    }

    /// Adds an utterance. Without `auto_send`, returns everything said so far once it ends with "OK, go".
    pub fn add(&mut self, utterance: &str, auto_send: bool) -> Option<String> {
        if !self.text.is_empty() {
            self.text.push(' ');
        }
        self.text.push_str(utterance);
        if auto_send {
            return None;
        }
        // Looked for in the whole draft, because a pause can separate the two words.
        let question = before_go(&self.text)?.to_owned();
        self.clear();
        (!question.is_empty()).then_some(question)
    }
}

/// The text before a final "OK, go", or nothing if it does not end that way.
pub fn before_go(text: &str) -> Option<&str> {
    let (rest, go) = split_last_word(text);
    let (rest, ok) = split_last_word(rest);
    let is_go = command::words(go) == ["go"];
    let is_ok = matches!(command::words(ok).as_slice(), [word] if word == "ok" || word == "okay");
    (is_go && is_ok).then(|| rest.trim_end_matches([' ', ',']))
}

fn split_last_word(text: &str) -> (&str, &str) {
    let text = text.trim_end_matches([' ', '-']);
    let start = text
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace() || *c == '-')
        .map_or(0, |(index, c)| index + c.len_utf8());
    text.split_at(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_auto_send_it_collects_until_taken() {
        let mut draft = Draft::default();
        assert_eq!(draft.take(), None);
        assert_eq!(draft.add("What day is it", true), None);
        assert_eq!(draft.add("in Tokyo?", true), None);
        assert_eq!(draft.take().unwrap(), "What day is it in Tokyo?");
        assert!(draft.is_empty());
    }

    #[test]
    fn otherwise_waits_for_ok_go() {
        let mut draft = Draft::default();
        assert_eq!(draft.add("What day is it", false), None);
        assert_eq!(draft.add("in Tokyo?", false), None);
        assert_eq!(draft.text(), "What day is it in Tokyo?");
        assert_eq!(
            draft.add("Okay, go.", false).unwrap(),
            "What day is it in Tokyo?"
        );
        assert!(draft.is_empty());
    }

    #[test]
    fn a_pause_can_separate_the_two_words() {
        let mut draft = Draft::default();
        assert_eq!(draft.add("Tell me more. OK.", false), None);
        assert_eq!(draft.add("Go!", false).unwrap(), "Tell me more.");
    }

    #[test]
    fn sends_nothing_when_nothing_was_said() {
        let mut draft = Draft::default();
        assert_eq!(draft.add("OK, go.", false), None);
        assert!(draft.is_empty());
    }

    #[test]
    fn finds_ok_go_only_at_the_end() {
        for said in ["Hi, OK, go", "Hi okay go!", "Hi OK-go.", "Hi, O.K., go."] {
            assert_eq!(before_go(said), Some("Hi"), "{said}");
        }
        for said in [
            "Is it OK to go?",
            "OK, go to the store",
            "Where did it go?",
            "Go",
            "",
        ] {
            assert_eq!(before_go(said), None, "{said}");
        }
    }
}
