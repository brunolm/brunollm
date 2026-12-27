use crate::command::{self, Command};

#[derive(Debug, PartialEq)]
pub enum Action {
    Ask(String),
    Reset,
    Stop,
    Sleep,
    Wake,
    Transcribe(bool),
    ClearTranscript,
    Watch(bool),
    Focus(bool),
}

/// Decides what each utterance means given whether the assistant is awake.
pub struct Session {
    active: bool,
}

impl Session {
    /// Starts asleep, because everything said while awake is sent to an AI provider.
    pub fn new() -> Self {
        Self { active: false }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Returns what the app should do about this utterance, if anything.
    pub fn hear(&mut self, transcript: &str) -> Option<Action> {
        let command = command::parse(transcript);
        if !self.active {
            return match command {
                Some(Command::Wake) => {
                    self.active = true;
                    Some(Action::Wake)
                }
                Some(Command::Focus(on)) => Some(Action::Focus(on)),
                _ => None,
            };
        }
        match command {
            Some(Command::Sleep) => {
                self.active = false;
                Some(Action::Sleep)
            }
            Some(Command::Reset) => Some(Action::Reset),
            Some(Command::Stop) => Some(Action::Stop),
            Some(Command::Transcribe(on)) => Some(Action::Transcribe(on)),
            Some(Command::Watch(on)) => Some(Action::Watch(on)),
            Some(Command::Focus(on)) => Some(Action::Focus(on)),
            Some(Command::ClearTranscript) => Some(Action::ClearTranscript),
            Some(Command::Wake) => None,
            None => Some(Action::Ask(transcript.to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asleep_it_only_wakes_up_and_changes_the_volume() {
        let mut session = Session::new();
        assert_eq!(session.hear("What day is it?"), None);
        assert_eq!(session.hear("Reset"), None);
        assert_eq!(session.hear("When should I wake up?"), None);
        assert_eq!(session.hear("Focus."), Some(Action::Focus(true)));
        assert_eq!(session.hear("Unfocus."), Some(Action::Focus(false)));
        assert!(!session.is_active());

        assert_eq!(session.hear("Wake up."), Some(Action::Wake));
        assert!(session.is_active());
    }

    #[test]
    fn awake_it_answers_everything_until_told_to_sleep() {
        let mut session = Session::new();
        session.set_active(true);
        for said in ["What day is it?", "Tell me more.", "And tomorrow?"] {
            assert_eq!(session.hear(said), Some(Action::Ask(said.into())));
        }
        assert_eq!(session.hear("Wake up"), None);
        assert_eq!(session.hear("Focus"), Some(Action::Focus(true)));
        assert_eq!(session.hear("Stop"), Some(Action::Stop));
        assert_eq!(session.hear("Reset"), Some(Action::Reset));

        assert_eq!(session.hear("Sleep."), Some(Action::Sleep));
        assert_eq!(session.hear("Tell me more."), None);
    }
}
