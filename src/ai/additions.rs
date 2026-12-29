use std::io::Write;
use std::process::ChildStdin;
use std::sync::{Mutex, MutexGuard};

/// Turns text into input for the tool, or nothing if the tool is not ready for it.
type Encode = Box<dyn Fn(&str) -> Option<String> + Send>;

/// How a provider's tool takes more messages while it runs.
pub(super) struct Format {
    pub encode: Encode,
    /// Whether the tool says when the AI has read a message. The others only finish once it has read them all.
    pub confirms: bool,
    /// Ends the current step, so that the AI reads what is waiting right away, if the tool can do that.
    pub interrupt: Option<String>,
}

/// Lets another thread add to a question while the AI is working on it.
#[derive(Default)]
pub struct Additions {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    stdin: Option<ChildStdin>,
    format: Option<Format>,
    /// What the AI has not confirmed to have read yet.
    unread: Vec<String>,
    /// Whether the current step was told to end. A second order would end the step after it too.
    is_interrupting: bool,
}

impl Additions {
    /// Returns whether it will still be part of the answer.
    pub fn add(&self, text: &str) -> bool {
        let mut state = self.lock();
        let Some(format) = &state.format else {
            return false;
        };
        let confirms = format.confirms;
        let Some(message) = (format.encode)(text) else {
            return false;
        };
        if !state.write(&message) {
            return false;
        }
        if confirms {
            state.unread.push(text.to_owned());
        }
        true
    }

    /// Whether it will become known when the AI has read an addition.
    pub fn confirms(&self) -> bool {
        self.lock()
            .format
            .as_ref()
            .is_some_and(|format| format.confirms)
    }

    /// Makes the AI read what is waiting now, at the cost of its current step. Returns whether it will.
    pub fn hurry(&self) -> bool {
        let mut state = self.lock();
        if state.unread.is_empty() || state.is_interrupting {
            return false;
        }
        let interrupt = state
            .format
            .as_ref()
            .and_then(|format| format.interrupt.clone());
        state.is_interrupting = interrupt.is_some_and(|interrupt| state.write(&interrupt));
        state.is_interrupting
    }

    pub(super) fn open(&self, stdin: Option<ChildStdin>, format: Option<Format>) {
        let mut state = self.lock();
        state.stdin = stdin;
        state.format = format;
    }

    pub(super) fn reply(&self, message: &str) {
        self.lock().write(message);
    }

    /// Notes that the AI has read everything in `text`.
    pub(super) fn mark_read(&self, text: &str) {
        self.lock()
            .unread
            .retain(|unread| !text.contains(unread.as_str()));
    }

    /// Call it when the AI has ended its step early. Returns false if it goes on, because something is waiting.
    pub(super) fn finish_interrupted(&self) -> bool {
        let mut state = self.lock();
        state.is_interrupting = false;
        if state.unread.is_empty() {
            *state = State::default();
            return true;
        }
        false
    }

    /// Call it when the AI has answered. Returns false if another answer follows, because something came too
    /// late for this one. Otherwise nothing can be added anymore.
    pub(super) fn finish(&self) -> bool {
        let mut state = self.lock();
        let unread = std::mem::take(&mut state.unread);
        if unread.is_empty() {
            *state = State::default();
            return true;
        }
        false
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

impl State {
    fn write(&mut self, message: &str) -> bool {
        self.stdin
            .as_mut()
            .is_some_and(|stdin| stdin.write_all(message.as_bytes()).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;
    use crate::process::Helper;

    fn open(additions: &Additions) -> Helper {
        let mut command = Command::new("cmd");
        command
            .args(["/c", "more"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null());
        let mut program = Helper::spawn(&mut command).unwrap();
        let format = Format {
            encode: Box::new(|text| Some(format!("{text}\n"))),
            confirms: true,
            interrupt: Some("interrupt\n".into()),
        };
        additions.open(program.child.stdin.take(), Some(format));
        program
    }

    #[test]
    fn takes_nothing_before_the_start_or_after_the_answer() {
        let additions = Additions::default();
        assert!(!additions.add("Too early"));
        let _program = open(&additions);
        assert!(additions.finish());
        assert!(!additions.add("Too late"));
    }

    #[test]
    fn interrupts_once_and_only_for_something_unread() {
        let additions = Additions::default();
        let _program = open(&additions);
        assert!(!additions.hurry());
        assert!(additions.add("Also the price"));
        assert!(additions.hurry());
        assert!(!additions.hurry());

        assert!(!additions.finish_interrupted());
        additions.mark_read("Also the price");
        assert!(!additions.hurry());
        assert!(additions.finish());
    }

    #[test]
    fn waits_for_another_answer_only_if_something_was_not_read() {
        let additions = Additions::default();
        let _program = open(&additions);
        assert!(additions.add("Also the price"));
        assert!(additions.add("And the color"));
        additions.mark_read("Also the price");
        assert!(!additions.finish());

        assert!(additions.add("And the size"));
        additions.mark_read("And the size");
        assert!(additions.finish());
    }
}
