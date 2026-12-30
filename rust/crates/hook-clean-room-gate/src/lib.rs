//! PreToolUse (Bash, PowerShell, Read, Grep): holds a subagent whose brief carries `[clean-room: <reason>]` to the
//! clean room (KIT-T2444). Its `q code|sym|file|lines` calls carry `--clean-room`, the searches that cannot take the
//! switch are refused, and no Read, Grep or shell command names a file in the project's `closed_paths`.
//!
//! It keeps an honest agent from reading closed files by habit or mistake and is no wall against one that hides a command.
//! Spellings hidden beyond those the tests hold are out of scope: a wall is a checkout without the files, or file rights.
//!
//! No ignore marker and no exclusion lifts a refusal: the agent it binds would be the one writing them. Every other
//! agent and the main thread pass.

mod addresses;
mod brief;
mod closed;
mod commands;
mod readings;

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::jspath::{self, Style};
use kit_shell::shell_segments::to_path;

use crate::closed::Closed;

pub const CHECK: &dyn Check = &CleanRoomGate;

const CHECK_ID: &str = "clean-room";

pub struct CleanRoomGate;

fn absolute(call: &Call, path: &str) -> String {
    jspath::resolve(Style::native(), call.work_dir(), &[&to_path(path, &call.env)])
}

/// What the call does that the clean room forbids.
fn breach(call: &Call) -> Option<String> {
    let input = call.payload.tool_input();
    let text = |key: &str| input.get(key).and_then(|v| v.as_str()).unwrap_or("");
    let closed = Closed::new(call);
    match call.payload.tool_name() {
        "Read" => {
            let file = absolute(call, text("file_path"));
            closed.holds(&file).then(|| format!("Read of {file}, which closed_paths lists"))
        }
        "Grep" => {
            let path = absolute(call, text("path"));
            if closed.holds(&path) {
                Some(format!("Grep of {path}, which closed_paths lists"))
            } else {
                kit_base::local_files::is_dir(&path)
                    .then(|| "Grep of a directory: search with `q code <text> --clean-room --path <dir>`".to_string())
            }
        }
        _ => commands::breach(call, text("command"), closed.has_list(), &|word| closed.holds(&absolute(call, word))),
    }
}

impl Check for CleanRoomGate {
    fn name(&self) -> &'static str {
        "clean-room-gate"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        if call.agent().is_empty() || !brief::is_clean_room(&call.transcript()) {
            return Ok(Answer::pass());
        }
        Ok(match breach(call) {
            Some(what) => Answer::refuse(format!(
                "\nBLOCKED: this brief is clean-room work (check-id {CHECK_ID}): {what}.\n  Put --clean-room on every q code, sym, file and lines call, and leave closed files unread. A project with no closed_paths in .ai/config.yml counts every file as closed: it declares them first. If the work needs one, end and report it.\n"
            )),
            None => Answer::pass(),
        })
    }

    /// An unjudged call of a clean-room agent is refused: what it would print cannot be taken back.
    fn at_limit(&self, call: &Call) -> Answer {
        if call.agent().is_empty() || !brief::is_clean_room(&call.transcript()) {
            return Answer::pass();
        }
        Answer::refuse(format!("\nBLOCKED: a clean-room call could not be checked (check-id {CHECK_ID}). Run it again.\n"))
    }
}
