//! What a finished compile call proves. Silence proves nothing: a command may send cargo's text to a file or filter it
//! away, so only cargo's own closing line, or an exit status that speaks for the compile, is a pass.

use std::sync::LazyLock;

use hook_file_rules::crate_checks::{exit_covers_every_compile, outcome_failed, was_killed, was_link_locked};
use regex::Regex;

pub enum Outcome {
    Passed,
    /// Nothing shows a failure and nothing proves the compile ran to its end.
    Unproven,
    /// A failure with nothing to read it from.
    Silent,
    Broke { failed: bool, killed: bool, locked: bool },
}

/// Cargo's own closing lines.
static RAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*(?:Finished |test result: )").expect("a fixed pattern"));
/// Cargo's exit code for a failure, as a shell or the run reports it.
static FAILED_CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bexit(?:=| code:? | )101\b").expect("a fixed pattern"));
static ZERO_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^exit=0\s*$").expect("a fixed pattern"));

/// `errored` is a call that ended non-zero.
pub fn of(command: &str, output: &str, compile_only: bool, errored: bool) -> Outcome {
    let failed = outcome_failed(output, compile_only);
    let (killed, locked) = (was_killed(output), was_link_locked(output));
    if failed || killed || locked {
        return Outcome::Broke { failed, killed, locked };
    }
    if RAN.is_match(output) {
        return Outcome::Passed;
    }
    if errored || FAILED_CODE.is_match(output) {
        return Outcome::Silent;
    }
    // An `exit=0` a command echoed is cargo's own where no pipe stands between them.
    let echoed = ZERO_LINE.is_match(output) && !command.replace("||", "").replace("2>&1", "").contains('|');
    if echoed || exit_covers_every_compile(command, command.contains("pipefail")) {
        Outcome::Passed
    } else {
        Outcome::Unproven
    }
}
