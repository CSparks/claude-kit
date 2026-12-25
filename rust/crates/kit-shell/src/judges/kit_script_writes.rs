//! A file a published kit script wrote belongs to the session that ran the script (hooks/lib/kit-script-writes.mjs). A
//! call that is only the script records the files it is known to write with their mtime; a later edit changes the mtime.

use std::collections::HashSet;
use std::sync::LazyLock;

use kit_base::jspath::{basename, join, realpath, Style};
use kit_base::stat_cache::mtime_ms;
use kit_base::Env;
use kit_store::registry::{read_registry, registry_path};
use kit_store::turn_state::TurnStore;
use regex::Regex;
use serde_json::{json, Value};

use crate::command_lead::{command_name, from_command_word};
use crate::inert::kit_runtime_script::is_kit_runtime_script;
use crate::inert::node_args::node_script_path;
use crate::shell_cwd::command_cwd;
use crate::shell_segments::{segments, shell_args};

use super::pattern;

const SLOT: &str = "script-authored";
const KIT_PROJECT: &str = "claude-kit";
const RECORDS_MAX: usize = 2000;

static NODE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^node$"));
// The paths each published script writes outside the kit store.
static MODEL_REFRESH_OUTPUT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^research/models-[0-9]{4}-[0-9]{2}-[0-9]{2}\.md$"));

/// The script's file name when the whole command is one `node <published kit script>` call, else empty.
pub fn lone_kit_script(command: &str, start: &str, shell: &str, env: &Env) -> String {
    let parts = segments(command, shell);
    let [part] = parts.parts.as_slice() else { return String::new() };
    if parts.ambiguous() {
        return String::new();
    }
    let args = shell_args(from_command_word(&part.text));
    if !args.first().is_some_and(|first| NODE.is_match(&command_name(first))) {
        return String::new();
    }
    let script = node_script_path(&args[1..]);
    if script.is_empty() || !is_kit_runtime_script(&script, &command_cwd(command, start, Some(0), shell, env), env) {
        return String::new();
    }
    basename(Style::native(), &script).to_lowercase()
}

/// True when the published script `name` is known to write `rel` (repo-relative, POSIX).
pub fn script_writes(name: &str, rel: &str) -> bool {
    name == "model-refresh.mjs" && MODEL_REFRESH_OUTPUT.is_match(rel)
}

/// The registered claude-kit checkout, empty when none.
pub fn kit_checkout(env: &Env) -> String {
    let registry = read_registry(&registry_path(env));
    let registered = registry.project(KIT_PROJECT).unwrap_or("");
    if registered.is_empty() {
        return String::new();
    }
    realpath(registered).unwrap_or_else(|| registered.to_string())
}

pub fn record_script_authored(turns: &TurnStore, root: &str, rel: &str, session: &str, mtime: f64) {
    if !root.is_empty() && !rel.is_empty() && !session.is_empty() && mtime != 0.0 {
        turns.append_record(root, SLOT, &json!({ "p": rel, "s": session, "m": mtime }));
    }
}

/// The sessions whose script call wrote `rel` as it stands at `mtime`.
pub fn script_authors(turns: &TurnStore, root: &str, rel: &str, mtime: f64) -> HashSet<String> {
    let records = turns.read_records(root, SLOT);
    records[records.len().saturating_sub(RECORDS_MAX)..]
        .iter()
        .filter(|r| r.get("p").and_then(Value::as_str) == Some(rel) && r.get("m").and_then(Value::as_f64) == Some(mtime))
        .map(|r| r.get("s").and_then(Value::as_str).unwrap_or("").to_string())
        .collect()
}

/// True when a script call of another session wrote `rel` as it stands now.
pub fn authored_by_other(turns: &TurnStore, root: &str, rel: &str, session: &str) -> bool {
    let Ok(meta) = std::fs::metadata(join(Style::native(), &[root, rel])) else { return false };
    let authors = script_authors(turns, root, rel, mtime_ms(&meta));
    !authors.is_empty() && !authors.contains(session)
}
