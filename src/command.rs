#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Sleep,
    Wake,
    Mute(bool),
    Stop,
    Cancel,
    Reset,
    Transcribe(bool),
    ClearTranscript,
    Watch(bool),
    Focus(bool),
}

impl Command {
    /// The usual way to say it.
    pub fn phrase(self) -> &'static str {
        match self {
            Self::Sleep => "sleep",
            Self::Wake => "wake up",
            Self::Mute(true) => "mute",
            Self::Mute(false) => "unmute",
            Self::Stop => "stop",
            Self::Cancel => "cancel",
            Self::Reset => "reset",
            Self::Transcribe(true) => "start transcribing",
            Self::Transcribe(false) => "stop transcribing",
            Self::ClearTranscript => "reset transcribing",
            Self::Watch(true) => "start watching",
            Self::Watch(false) => "stop watching",
            Self::Focus(true) => "focus",
            Self::Focus(false) => "unfocus",
        }
    }
}

/// Finds a spoken command, which must be the entire utterance, so that "Why do cats sleep so much?"
/// stays a question.
pub fn parse(transcript: &str) -> Option<Command> {
    let words = words(transcript);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    parse_words(without_politeness(&words))
}

/// Finds a command at the end of a transcript, along with the words before it.
pub fn parse_ending(transcript: &str) -> Option<(String, Command)> {
    const LONGEST_COMMAND: usize = 5;
    let words = words(transcript);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let words = without_politeness(&words);
    let earliest = words.len().saturating_sub(LONGEST_COMMAND);
    (earliest..words.len()).find_map(|start| {
        let (before, command) = words.split_at(start);
        Some((before.join(" "), parse_words(command)?))
    })
}

/// The words of a transcript in lowercase and without punctuation.
pub fn words(transcript: &str) -> Vec<String> {
    transcript
        .replace('-', " ")
        .split_whitespace()
        .map(|word| {
            word.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        })
        .filter(|word| !word.is_empty())
        .collect()
}

fn without_politeness<'a>(mut words: &'a [&'a str]) -> &'a [&'a str] {
    while let [
        "ok" | "okay" | "please" | "now" | "hey" | "alright",
        rest @ ..,
    ] = words
    {
        words = rest;
    }
    while let [rest @ .., "please" | "now"] = words {
        words = rest;
    }
    words
}

fn parse_words(words: &[&str]) -> Option<Command> {
    match words {
        ["sleep"] | ["go", "to", "sleep"] => Some(Command::Sleep),
        ["wake", "up"] | ["wakeup"] => Some(Command::Wake),
        ["mute"] => Some(Command::Mute(true)),
        ["unmute" | "unmuted"] | ["un", "mute"] => Some(Command::Mute(false)),
        ["stop"] | ["stop", "talking"] => Some(Command::Stop),
        ["cancel"] | ["cancel", "that"] => Some(Command::Cancel),
        ["reset"]
        | ["reset", "conversation"]
        | ["reset", "the", "conversation"]
        | ["new", "conversation"]
        | ["start", "a", "new", "conversation"] => Some(Command::Reset),
        ["start", "transcribing"] => Some(Command::Transcribe(true)),
        ["start", "watching"] | ["start", "watching", "my" | "the", "screen" | "screens"] => {
            Some(Command::Watch(true))
        }
        ["stop", "watching"] | ["stop", "watching", "my" | "the", "screen" | "screens"] => {
            Some(Command::Watch(false))
        }
        ["focus"] => Some(Command::Focus(true)),
        ["unfocus" | "unfocused"] | ["un", "focus"] => Some(Command::Focus(false)),
        ["stop", "transcribing"] => Some(Command::Transcribe(false)),
        [
            "reset" | "clear",
            "transcribing" | "transcription" | "transcript",
        ]
        | ["reset" | "clear", "the", "transcription" | "transcript"]
        | ["reset" | "clear", "computer", "audio"] => Some(Command::ClearTranscript),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_commands_on_their_own() {
        for (said, command) in [
            ("Sleep.", Command::Sleep),
            ("Okay, go to sleep now.", Command::Sleep),
            ("Wake up!", Command::Wake),
            ("Wake-up", Command::Wake),
            ("Mute.", Command::Mute(true)),
            ("Unmute!", Command::Mute(false)),
            ("Un-mute, please.", Command::Mute(false)),
            ("Stop!", Command::Stop),
            ("Stop talking, please.", Command::Stop),
            ("Cancel.", Command::Cancel),
            ("Cancel that, please.", Command::Cancel),
            ("Reset.", Command::Reset),
            ("Start a new conversation.", Command::Reset),
            ("Start transcribing.", Command::Transcribe(true)),
            ("Stop transcribing.", Command::Transcribe(false)),
            ("Reset transcribing.", Command::ClearTranscript),
            ("Clear the transcript, please.", Command::ClearTranscript),
            ("Clear computer audio.", Command::ClearTranscript),
            ("Start watching my screen.", Command::Watch(true)),
            ("Stop watching.", Command::Watch(false)),
            ("Focus.", Command::Focus(true)),
            ("Unfocus!", Command::Focus(false)),
            ("Un-focus.", Command::Focus(false)),
        ] {
            assert_eq!(parse(said), Some(command), "{said}");
        }
    }

    #[test]
    fn questions_that_mention_a_command_are_questions() {
        for said in [
            "How much sleep do I need?",
            "When should I wake up?",
            "How do I mute a tab?",
            "Unmute the video.",
            "How do I stop a Windows service?",
            "Stop signs are red, why?",
            "How do I cancel my subscription?",
            "Cancel my meeting.",
            "How do I reset my router?",
            "When did people start watching television?",
            "How do I focus better?",
            "Focus on the second part.",
            "How do I clear computer audio problems?",
            "Please",
            "",
        ] {
            assert_eq!(parse(said), None, "{said}");
        }
    }

    #[test]
    fn finds_a_command_after_other_words() {
        assert_eq!(
            parse_ending("The capital is Canberra. Stop!"),
            Some(("the capital is canberra".into(), Command::Stop))
        );
        assert_eq!(
            parse_ending("is Canberra go to sleep"),
            Some(("is canberra".into(), Command::Sleep))
        );
        assert_eq!(parse_ending("Sleep"), Some((String::new(), Command::Sleep)));
        assert_eq!(parse_ending("Stop signs are red"), None);
    }
}
