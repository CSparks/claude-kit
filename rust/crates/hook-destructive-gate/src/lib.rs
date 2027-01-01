//! PreToolUse (Bash, PowerShell): refuses the few commands whose loss neither git nor a later check can undo. The list
//! is [`list::LIST`]. A command on it that would lose nothing passes, every other command passes, and so does one that
//! cannot be read (an unresolved variable, or a quote in doubt on its line or above it).
//! A command inside another is not read; only one that stands deeper than any check reads is refused, by its words. So is
//! a line with a `case` statement, a `coproc` or a `$'` string that cannot be read for certain, whatever it names.
//!
//! It takes over the before-command half of `hooks/source-shell-gate.mjs` and `hooks/tree-delete-gate.mjs`.
//!
//! An ordinary call reads no file and starts no program. A listed command starts one git to learn what would be lost;
//! when git cannot say, or the check's time is up, the command is refused.

pub mod command;
pub mod list;
mod loss;

pub use loss::throwaway;

use hook_core::{Answer, Call, Check, Verdict};
use kit_shell::deeper_commands::TOO_DEEP_MESSAGE;
use kit_shell::shell_segments::{readings, shell_of_tool};
use kit_store::exclusions::exclude_footer;

pub const CHECK: &dyn Check = &DestructiveGate;

const CHECK_ID: &str = "destructive-command";

pub struct DestructiveGate;

/// The refusal of a line in which a listed command may stand deeper than commands are read, or in a form that may run
/// anything. The other checks leave such a form to this one.
fn hidden(call: &Call) -> Option<Answer> {
    let (command, tool) = (call.payload.command(), call.payload.tool_name());
    let why = if list::hides_one(command, tool) {
        format!("a command that can lose work is hidden in this line. {TOO_DEEP_MESSAGE}")
    } else {
        let doubt = readings(command, shell_of_tool(tool)).doubt?;
        format!("what this line runs cannot be told, so it may lose work. {}", doubt.message())
    };
    Some(Answer::refuse(format!("\nBLOCKED: {why}\n{}", exclude_footer(CHECK_ID, &call.transcript()))))
}

impl Check for DestructiveGate {
    fn name(&self) -> &'static str {
        "destructive-gate"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let input = call.payload.tool_input();
        let Some(command) = input.get("command").and_then(|c| c.as_str()) else { return Ok(Answer::pass()) };
        if let Some(refusal) = hidden(call) {
            return Ok(refusal);
        }
        for found in list::listed(command, call.payload.tool_name(), &call.cwd, &call.env) {
            if let Some(lost) = loss::of(&found, call) {
                return Ok(Answer::refuse(format!(
                    "\nBLOCKED: {} would lose {lost}\n  Safe way: {}\n{}",
                    found.entry.name,
                    found.entry.safe,
                    exclude_footer(CHECK_ID, &call.transcript())
                )));
            }
        }
        Ok(Answer::pass())
    }

    /// A listed command that was not judged is refused, unless its text alone says it loses nothing. The disk or git may
    /// be what was slow, so neither is asked.
    fn at_limit(&self, call: &Call) -> Answer {
        if let Some(refusal) = hidden(call) {
            return refusal;
        }
        let listed = list::listed_by_text(call.payload.command(), call.payload.tool_name(), &call.cwd, &call.env);
        let Some(found) = listed.iter().find(|found| !loss::none_by_text(found, call)) else { return Answer::pass() };
        Answer::refuse(format!(
            "\nBLOCKED: {} could not be checked: the check passed its time limit or crashed, so what the command would lose is not known.\n  Safe way: {}\n  Or run it again when the machine is less loaded.\n{}",
            found.entry.name,
            found.entry.safe,
            exclude_footer(CHECK_ID, &call.transcript())
        ))
    }
}
