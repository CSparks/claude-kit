//! Where the current turn starts and what the assistant last said, read from the session transcript
//! (hooks/lib/turn-transcript.mjs).

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Turn {
    /// The time of the newest typed user entry, 0 when there is none.
    pub turn_start_ms: i64,
    pub last_assistant: Option<String>,
}

/// True for a user entry the harness wrote rather than the maintainer.
pub fn is_system_notice(_text: &str) -> bool {
    todo!()
}

/// An unreadable file gives the default.
pub fn parse_transcript(_file: &str) -> Turn {
    todo!()
}
