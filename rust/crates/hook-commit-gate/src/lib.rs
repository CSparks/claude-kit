//! PreToolUse (Bash|PowerShell): a `git commit` of code is tied to the work store, carries no file another writer
//! holds or a shell wrote by hand, and leaves the repo's own rules kept (hooks/commit-gate.mjs).
//!
//! A command that names no `git` with `commit`, `add` or `stage` leaves before any file access. git starts only for a
//! commit.

mod claims;
mod commits;
mod coverage;
mod docs;
mod embed_list;
mod embeds;
mod gate;
mod named_folder;
mod ownership;
mod parse;
mod pins;
mod provenance;
mod push_coverage;
mod records;
mod repo;
mod staged_patch;
mod unchecked;

use hook_core::{Answer, Budget, Call, Check, Verdict};

pub use embed_list::{EmbedList, EMBED_LIST};

pub const CHECK: &dyn Check = &CommitGate;

pub struct CommitGate;

fn holds(command: &str, word: &str) -> bool {
    command.as_bytes().windows(word.len()).any(|part| part.eq_ignore_ascii_case(word.as_bytes()))
}

/// Every command that can commit or add holds these texts.
fn may_commit(command: &str) -> bool {
    let named = |text: &str| holds(text, "git") && ["commit", "add", "stage"].iter().any(|word| holds(text, word));
    named(command) || named(&kit_shell::deeper_commands::unsplit(command))
}

impl Check for CommitGate {
    fn name(&self) -> &'static str {
        "commit-gate"
    }

    fn check_id(&self) -> &'static str {
        "commit-gate"
    }

    /// A commit reads the index, the changed set and the pins from git; no other command starts a program.
    fn budget_for(&self, call: &Call) -> Budget {
        if may_commit(call.payload.command()) { Budget { ms: 4000, starts: 20 } } else { Budget::ORDINARY }
    }

    fn run(&self, call: &Call) -> Verdict {
        if !may_commit(call.payload.command()) {
            return Ok(Answer::pass());
        }
        Ok(gate::judge(call))
    }

    fn at_limit(&self, call: &Call) -> Answer {
        if may_commit(call.payload.command()) { gate::unjudged(call) } else { Answer::pass() }
    }
}
