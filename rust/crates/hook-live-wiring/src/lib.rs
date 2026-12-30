//! PreToolUse (Write|Edit|Bash|PowerShell): `hooks/hooks.json` of the kit's checkout. Every running session reads that file
//! and reads it again as soon as it changes, committed or not, so a change there switches the checks of the whole machine
//! (KIT-T2597). By Write and Edit it may become only what a trial proved or what is committed; a shell command that names it
//! may only read it. A command that writes it without its name (`git stash pop`, a glob, a script file) is not seen.

use std::fs;
use std::sync::LazyLock;

use hook_core::{Answer, Budget, Call, Check, Verdict};
use kit_base::exec::git_try;
use kit_base::jspath::{self, Style};
use kit_base::paths::{git_root, git_root_of_file};
use kit_shell::judges::named_file::NamedFile;
use kit_shell::shell_segments::shell_of_tool;
use serde_json::Value;

pub const CHECK: &dyn Check = &LiveWiring;

const LIVE: &str = "hooks/hooks.json";
/// A checkout with this file is what a plugin is installed from.
const MARKETPLACE: &str = ".claude-plugin/marketplace.json";
/// The wiring the last trial proved (`cargo test -p hook-service --test claude_trial -- --ignored`), in the checkout.
pub const PROVED: &str = "rust/target/proved-hooks.json";

/// The file by the path of the checkout, from another folder.
const BY_PATH: &str = "/claude-kit/hooks/hooks.json";
/// Files of the same name in the checkout that no Claude Code session reads.
const OTHER_WIRINGS: [&str; 2] = ["codex/hooks.json", "legacy/hooks.json"];
static WIRING: LazyLock<NamedFile> = LazyLock::new(|| NamedFile::new("hooks.json", LIVE));

pub struct LiveWiring;

fn below(root: &str, file: &str) -> String {
    jspath::join(Style::native(), &[root, file])
}

fn is_installed_from(root: &str) -> bool {
    !root.is_empty() && fs::exists(below(root, MARKETPLACE)).unwrap_or(false)
}

/// Whether a shell command names the live file, in the checkout it runs in or by the checkout's path, and is no plain read.
fn shell_writes(call: &Call, command: &str) -> bool {
    let plain = OTHER_WIRINGS.iter().fold(command.replace('\\', "/"), |text, other| text.replace(other, "other-wiring"));
    if !WIRING.is_in(&plain) || !WIRING.is_written_by(&plain, shell_of_tool(call.payload.tool_name())) {
        return false;
    }
    plain.to_ascii_lowercase().contains(BY_PATH) || is_installed_from(&git_root(&call.cwd, &call.env))
}

/// Whether two files lie in one folder, whichever way their paths are spelled (a short Windows name, a link).
fn same_folder(one: &str, other: &str) -> bool {
    let folder = |file: &str| fs::canonicalize(jspath::dirname(Style::native(), file)).ok();
    folder(one).is_some_and(|found| folder(other) == Some(found))
}

fn json(text: &str) -> Option<Value> {
    serde_json::from_str(text).ok()
}

/// What the file holds once the call has run; `None` when the call would not change it.
fn outcome(call: &Call, file: &str) -> Option<String> {
    let input = call.payload.tool_input();
    let text = |key: &str| input.get(key).and_then(Value::as_str);
    if let Some(content) = text("content") {
        return Some(content.to_string());
    }
    let now = fs::read_to_string(file).ok()?.replace("\r\n", "\n");
    let old = text("old_string")?.replace("\r\n", "\n");
    let new = text("new_string")?;
    if !now.contains(&old) {
        return None;
    }
    let all = input.get("replace_all").and_then(Value::as_bool) == Some(true);
    Some(if all { now.replace(&old, new) } else { now.replacen(&old, new, 1) })
}

fn refusal() -> Answer {
    Answer::refuse(format!(
        "\nBLOCKED: {LIVE} of the kit's checkout is live: every running session reads it again as soon as it changes, without a commit or a publish (check-id live-wiring, KIT-T2597).\n  \
         Write the new wiring to rust/crates/hook-service/wiring/claude.json, which no session reads, and prove it in a session of its own:\n    \
         cargo test -p hook-service --test claude_trial -- --ignored\n  \
         What that trial proved may be written here, and so may the committed text, to go back: by the Write or Edit tool, never the shell. A shell command that only reads it passes.\n"
    ))
}

impl Check for LiveWiring {
    fn name(&self) -> &'static str {
        "live-wiring"
    }

    fn check_id(&self) -> &'static str {
        "live-wiring"
    }

    fn budget(&self) -> Budget {
        Budget::ORDINARY
    }

    fn run(&self, call: &Call) -> Verdict {
        let command = call.payload.command();
        if !command.is_empty() {
            return Ok(if shell_writes(call, command) { refusal() } else { Answer::pass() });
        }
        let named = call.payload.input_text("file_path");
        let file = jspath::resolve(Style::native(), &call.cwd, &[named]);
        if !file.replace('\\', "/").to_ascii_lowercase().ends_with(&format!("/{LIVE}")) {
            return Ok(Answer::pass());
        }
        let root = git_root_of_file(&file, &call.env);
        if !is_installed_from(&root) || !same_folder(&file, &below(&root, LIVE)) {
            return Ok(Answer::pass());
        }
        let Some(next) = outcome(call, &file) else { return Ok(Answer::pass()) };
        let committed = || git_try(&["show", &format!("HEAD:{LIVE}")], &root, &call.env).out;
        let is_known = json(&next).is_some_and(|next| {
            fs::read_to_string(below(&root, PROVED)).ok().and_then(|text| json(&text)).as_ref() == Some(&next) || json(&committed()) == Some(next)
        });
        Ok(if is_known { Answer::pass() } else { refusal() })
    }
}
