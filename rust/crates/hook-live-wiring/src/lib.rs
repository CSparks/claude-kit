//! PreToolUse (Write|Edit): `hooks/hooks.json` of the kit's checkout. Every running session reads that file and reads it
//! again as soon as it changes, committed or not, so an edit there switches the checks of the whole machine (KIT-T2597).
//! It may become only what a trial proved or what is committed. A shell write of it is not seen here.

use std::fs;

use hook_core::{Answer, Budget, Call, Check, Verdict};
use kit_base::exec::git_try;
use kit_base::jspath::{self, Style};
use kit_base::paths::git_root_of_file;
use serde_json::Value;

pub const CHECK: &dyn Check = &LiveWiring;

const LIVE: &str = "hooks/hooks.json";
/// A checkout with this file is what a plugin is installed from.
const MARKETPLACE: &str = ".claude-plugin/marketplace.json";
/// The wiring the last trial proved (`cargo test -p hook-service --test claude_trial -- --ignored`), in the checkout.
pub const PROVED: &str = "rust/target/proved-hooks.json";

pub struct LiveWiring;

fn below(root: &str, file: &str) -> String {
    jspath::join(Style::native(), &[root, file])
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
         What that trial proved may be written here, and so may the committed text, to go back.\n"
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
        let named = call.payload.input_text("file_path");
        let file = jspath::resolve(Style::native(), &call.cwd, &[named]);
        if !file.replace('\\', "/").to_ascii_lowercase().ends_with(&format!("/{LIVE}")) {
            return Ok(Answer::pass());
        }
        let root = git_root_of_file(&file, &call.env);
        let is_installed_from = !root.is_empty() && fs::exists(below(&root, MARKETPLACE)).unwrap_or(false);
        if !is_installed_from || !same_folder(&file, &below(&root, LIVE)) {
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
