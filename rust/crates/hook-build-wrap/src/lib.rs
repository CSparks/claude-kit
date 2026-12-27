//! PreToolUse (Bash|PowerShell): every Rust build runs under the machine build budget with its writer named
//! (hooks/build-wrap.mjs, KIT-D135). A foreground call lacking the prefix is refused once with the command to resend; the
//! call's input is never rewritten (KIT-T1924). A `builds` call that lacks only the writer passes, its sender noted for
//! `builds` to read (KIT-D232). Background calls are row-tag's.

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::jspath::{self, Style};
use kit_broker::broker_calls::uses_cargo;
use kit_broker::build_wrap::{needs_only_writer, safe_writer, shimmed_command, split_git_calls};
use kit_shell::hits::git_calls::git_calls;
use kit_shell::shell_segments::shell_of_tool;
use kit_store::block_triage::triage_footer;
use kit_store::tool_writes::writer_id;

mod broad_filter;
mod writer_notes;
pub use broad_filter::broad_filter;

pub const CHECK: &dyn Check = &BuildWrap;

const HEAD: &str = "build-wrap: a cargo build, or a builds --run / --wait, runs under the machine build budget with its writer named";
const GIT_BESIDE_ENV: &str = "The call also holds a git command, and the source-shell-write gate refuses a git call that sits beside an environment change. Send two calls:";

const SCRIPT_HELP: &str = "This script can start a build, whatever it is asked. To see its rules, read it with the Read tool.\n";

pub struct BuildWrap;

/// The folder of the shims that take cores from the budget before the real tool runs.
pub fn shim_dir(kit_root: &str) -> String {
    jspath::join(Style::native(), &[kit_root, "bin", "build-shims"])
}

fn block_text(resend: &str) -> String {
    [format!("{HEAD} (KIT-D135, KIT-T1924)."), "Resend the call with this prefix already in place (nothing is rewritten for you):".into(), String::new(), resend.into(), String::new()].join("\n")
}

fn suite_text(why: &str) -> String {
    format!(
        "build-wrap: {why}, so this runs a whole suite (KIT-T2381).\nName the tests or modules the change touches. A whole suite needs the maintainer's approval; with it, drop any near-empty filter and end the command with `# [tests-signoff: <his words>]` or `# [tests: periodic batch]`.\n"
    )
}

fn split_block_text(build: &str, git: &str) -> String {
    [
        format!("{HEAD} (KIT-D135, KIT-T1995)."),
        GIT_BESIDE_ENV.into(),
        String::new(),
        "Call 1, the build by itself with this prefix already in place (nothing is rewritten for you):".into(),
        String::new(),
        build.into(),
        String::new(),
        "Call 2, the git command by itself, with no prefix:".into(),
        String::new(),
        git.into(),
        String::new(),
    ]
    .join("\n")
}

fn unsplit_block_text() -> String {
    [
        format!("{HEAD} (KIT-D135, KIT-T1995)."),
        GIT_BESIDE_ENV.into(),
        "the build by itself with the prefix (export CLAUDE_KIT_BUILD_WRITER and export PATH in front of it), then the git command in its own call with no prefix.".into(),
        String::new(),
    ]
    .join("\n")
}

/// The command with the build prefix, `None` when it needs none.
fn shimmed(call: &Call, command: &str, writer: &str) -> Option<String> {
    let tool = call.payload.tool_name();
    shimmed_command(command, tool, &shim_dir(&call.kit_root), writer, call.payload.cwd(), &call.env)
}

/// True for a `builds` call the writer export alone would let through, once its sender is noted. Codex shells carry no
/// session for `builds` to find the note by.
fn noted(call: &Call, command: &str, writer: &str, whole: &str) -> bool {
    let who = safe_writer(writer);
    needs_only_writer(command)
        && !who.is_empty()
        && call.env.non_empty("PLUGIN_ROOT").is_none()
        && shimmed(call, whole, writer).is_none()
        && writer_notes::record(call, &who, command).is_ok()
}

fn block_for(call: &Call, command: &str, writer: &str, whole: &str) -> String {
    let shell = shell_of_tool(call.payload.tool_name());
    let count = |text: &str, shell: &str| git_calls(text, shell, &call.cwd, &call.env).len();
    let Some(split) = split_git_calls(command, shell, count) else { return block_text(whole) };
    let build = split.build.filter(|b| !b.is_empty()).and_then(|b| shimmed(call, &b, writer));
    match (build, split.git.filter(|g| !g.is_empty())) {
        (Some(build), Some(git)) => split_block_text(&build, &git),
        _ => unsplit_block_text(),
    }
}

impl Check for BuildWrap {
    fn name(&self) -> &'static str {
        "build-wrap"
    }

    fn check_id(&self) -> &'static str {
        "wrap"
    }

    fn run(&self, call: &Call) -> Verdict {
        let command = call.payload.command();
        if command.is_empty() {
            return Ok(Answer::pass());
        }
        if let Some(filter) = broad_filter(command, shell_of_tool(call.payload.tool_name())) {
            return Ok(Answer::refuse(format!("{}{}", suite_text(&filter), triage_footer(&call.transcript()))));
        }
        let background = call.payload.tool_input().get("run_in_background");
        if background.is_some_and(|v| v.as_bool() == Some(true) || v.as_str() == Some("true")) {
            return Ok(Answer::pass());
        }
        let writer = writer_id(call.payload.session_id(), &call.agent());
        let Some(whole) = shimmed(call, command, &writer) else { return Ok(Answer::pass()) };
        if noted(call, command, &writer, &whole) {
            return Ok(Answer::pass());
        }
        let help = command.split_whitespace().any(|word| word == "--help") && !uses_cargo(command);
        let hint = if help { SCRIPT_HELP } else { "" };
        Ok(Answer::refuse(format!("{}{hint}{}", block_for(call, command, &writer, &whole), triage_footer(&call.transcript()))))
    }
}
