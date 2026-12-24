//! UserPromptSubmit (hooks/big-ask-nudge.mjs): a prompt that is both long and names a wide or risky scope gets a
//! line about planning first. Advisory only.

use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::paths;
use regex::Regex;

pub const CHECK: &dyn Check = &BigAskNudge;

/// The shortest prompt, in UTF-16 units, that can be a big ask.
const MIN_LENGTH: usize = 150;
/// Case and word edges are ASCII, as in a JavaScript pattern without the `u` flag.
const SCOPE_SIGNALS: [&str; 12] = [
    "redesign",
    "architecture",
    "migrate",
    "new system",
    "from scratch",
    "overhaul",
    "rework the",
    "end-?to-?end",
    "across the (?:whole|entire)",
    "throughout the (?:whole|entire|codebase|system|app)",
    "every service",
    "system-?wide",
];
const NUDGE: &str = "big ask detected — engage plan → research (docs/research/) → task-loop before implementing (see /drain, /work); don't one-shot it.\n";

static SCOPE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?i-u)\b(?:{})\b", SCOPE_SIGNALS.join("|"))).expect("a fixed pattern")
});

pub struct BigAskNudge;

impl Check for BigAskNudge {
    fn name(&self) -> &'static str {
        "big-ask-nudge"
    }

    fn check_id(&self) -> &'static str {
        "big-ask"
    }

    fn run(&self, call: &Call) -> Verdict {
        // The prompt is read first: it costs no program, and finding the repo can.
        let prompt = call.payload.prompt();
        if prompt.encode_utf16().count() < MIN_LENGTH || !SCOPE.is_match(prompt) {
            return Ok(Answer::pass());
        }
        if !paths::adopted(&paths::git_root(call.work_dir(), &call.env)) {
            return Ok(Answer::pass());
        }
        Ok(Answer::pass().note(NUDGE))
    }
}
