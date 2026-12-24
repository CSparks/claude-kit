//! The `.ai/config.yml` knobs of the closing-reply, idle-stop and quiet-hours gates (hooks/lib/stop-rules-config.mjs).

use kit_base::{Clock, Env};

pub const QUIET_REASON: &str =
    "no questionnaire time: do the work that needs no feedback, decide reversible choices and record them, park the rest";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClosingLimits {
    pub words: u64,
    pub lines: u64,
    pub bullets: u64,
    pub bullet_words: u64,
}

/// The limit a reply he asked to expand is judged by.
pub const NO_LIMIT: u64 = u64::MAX;

pub const CLOSING_DEFAULTS: ClosingLimits = ClosingLimits { words: 120, lines: 8, bullets: 5, bullet_words: 30 };

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuietHours {
    /// Minutes after local midnight.
    pub start: u32,
    pub end: u32,
    /// The window as written, "23:00-09:00".
    pub label: String,
    pub emergency: bool,
}

pub fn closing_limits(_root: &str) -> ClosingLimits {
    todo!()
}

/// `None` when the project turns quiet hours off.
pub fn quiet_hours(_root: &str) -> Option<QuietHours> {
    todo!()
}

/// Whether the local time of `at` falls in the window.
pub fn in_quiet_hours(_hours: Option<&QuietHours>, _at: Clock) -> bool {
    todo!()
}

pub fn loop_rulings(_root: &str) -> Vec<String> {
    todo!()
}

/// The gates' clock: the call's, with its instant replaced by `CLAUDE_KIT_NOW` (ISO or epoch milliseconds) when set.
pub fn now_date(_env: &Env, _clock: Clock) -> Clock {
    todo!()
}
