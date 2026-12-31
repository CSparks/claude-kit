//! What a check answers. Each field is one channel of the JavaScript hook's output:
//!
//! | JavaScript | Here |
//! |---|---|
//! | `process.stderr.write(text); process.exit(2)` | [`Answer::refuse`] |
//! | `additionalContext` in the JSON on stdout | [`Answer::context`] |
//! | plain text on stdout, exit 0 | [`Answer::print`] |
//! | `updatedInput` | [`Answer::change_input`] |
//! | `systemMessage` | [`Answer::tell_user`] |
//! | text on stderr, exit 0 | [`Answer::warn`] where the agent is to read it, [`Answer::note`] for the log |
//! | `checkFault(gate, check, error)` and the hook goes on | [`Answer::fault`] |
//! | an error that reaches the hook's own `checkFault` | `?`, or `Err` from [`crate::Check::run`] |

use std::fmt;

use serde_json::{Map, Value};

/// A check that failed and was skipped. The core files it and tells the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub check: String,
    pub message: String,
}

impl Fault {
    pub fn new(check: &str, error: impl fmt::Display) -> Fault {
        Fault { check: check.to_string(), message: error.to_string() }
    }
}

/// `Answer::default()` passes the call and says nothing. Texts are kept to the byte, line ends included.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub refusal: Option<String>,
    pub context: Option<String>,
    pub changed_input: Option<Map<String, Value>>,
    pub user_message: Option<String>,
    pub printed: String,
    pub warnings: String,
    pub notes: String,
    pub faults: Vec<Fault>,
}

impl Answer {
    /// The call goes on.
    pub fn pass() -> Answer {
        Answer::default()
    }

    /// The call is refused and the agent reads `text`.
    pub fn refuse(text: impl Into<String>) -> Answer {
        Answer { refusal: Some(text.into()), ..Answer::default() }
    }

    /// Text the agent reads with the event. A second one follows on its own line.
    pub fn context(mut self, text: impl Into<String>) -> Answer {
        let text = text.into();
        self.context = Some(match self.context.take() {
            Some(before) => format!("{before}\n{text}"),
            None => text,
        });
        self
    }

    /// The tool runs with `input`: the whole of its arguments, changed and unchanged.
    pub fn change_input(mut self, input: Map<String, Value>) -> Answer {
        self.changed_input = Some(input);
        self
    }

    /// Text Chris sees.
    pub fn tell_user(mut self, text: impl Into<String>) -> Answer {
        self.user_message = Some(text.into());
        self
    }

    /// Plain text on standard output. The agent reads it at SessionStart and UserPromptSubmit; elsewhere only the
    /// transcript keeps it.
    pub fn print(mut self, text: &str) -> Answer {
        self.printed.push_str(text);
        self
    }

    /// A warning the agent reads however the call ends: in the event's context, or with the refusal. An event that
    /// carries no context keeps it as a note.
    pub fn warn(mut self, text: &str) -> Answer {
        self.warnings.push_str(text);
        self
    }

    /// Text for the debug log alone: nobody reads it.
    pub fn note(mut self, text: &str) -> Answer {
        self.notes.push_str(text);
        self
    }

    /// One of several checks in a hook failed; the others still count.
    pub fn fault(mut self, check: &str, error: impl fmt::Display) -> Answer {
        self.faults.push(Fault::new(check, error));
        self
    }

    pub fn is_refusal(&self) -> bool {
        self.refusal.is_some()
    }
}
