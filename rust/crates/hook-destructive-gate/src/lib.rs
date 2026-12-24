//! PreToolUse (Bash, PowerShell): refuses the few commands whose loss neither git nor a later check can undo. The list
//! is [`list::LIST`]. A command on it that would lose nothing passes, every other command passes, and so does one that
//! cannot be read (an unresolved quote or variable).
//!
//! It takes over the before-command half of `hooks/source-shell-gate.mjs` and `hooks/tree-delete-gate.mjs`.
//!
//! An ordinary call reads no file and starts no program. A listed command starts one git to learn what would be lost;
//! when git cannot say, the command is refused.

pub mod command;
pub mod list;
mod loss;

pub use loss::throwaway;

use hook_core::{Answer, Call, Check, Verdict};
use kit_store::exclusions::exclude_footer;

pub const CHECK: &dyn Check = &DestructiveGate;

const CHECK_ID: &str = "destructive-command";

pub struct DestructiveGate;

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
}
