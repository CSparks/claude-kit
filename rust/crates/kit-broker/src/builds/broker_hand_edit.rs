//! The warning a hand edit gets when it lands in a build input of a lane whose broker daemon is live
//! (hooks/lib/broker-hand-edit.mjs). Said once per session and lane; any error means no warning. A session counts as
//! warned only once the warning is built (`differences.json`).

use kit_base::jspath::{self, Style};
use kit_base::paths::git_root;
use kit_base::Env;
use kit_store::frameworks::turn_writes::superproject;
use kit_store::turn_state::TurnStore;
use serde_json::{Map, Value};

use crate::config::{read_broker_config, with_lane};
use crate::js_value;
use crate::path_relative::relative;
use crate::result::list_queue;

use super::dispatch_broker::{live_lane_of_file, LiveLane};

const WARNED_SLOT: &str = "broker-hand-edit";

pub struct HandEdit<'a> {
    pub file: &'a str,
    pub session_id: &'a str,
    /// The git root of `file`; None asks git.
    pub repo: Option<&'a str>,
    pub cwd: &'a str,
    pub kit_root: &'a str,
    pub now_ms: i64,
    pub env: &'a Env,
    pub turns: &'a TurnStore,
}

/// The warning the first time this session edits a lane's build input, else None.
pub fn hand_edit_warning(edit: &HandEdit) -> Option<String> {
    let style = Style::native();
    let repo = match edit.repo {
        Some(repo) => repo.to_string(),
        None => git_root(&jspath::dirname(style, edit.file), edit.env),
    };
    if repo.is_empty() {
        return None;
    }
    // The checkout whose config declares the broker: the superproject when the file sits in a submodule.
    let above = superproject(&repo, edit.env);
    let root = if above.is_empty() { repo } else { above };
    let rel = relative(style, &jspath::resolve(style, edit.cwd, &[&root]), &jspath::resolve(style, edit.cwd, &[edit.file]));
    let live = live_lane_of_file(&root, &rel, edit.env)?;
    warn_once(&root, &live, edit)
}

fn warn_once(root: &str, live: &LiveLane, edit: &HandEdit) -> Option<String> {
    let lane_name = live.lane.as_deref().filter(|lane| !lane.is_empty()).unwrap_or("root");
    let mut warned = match edit.turns.read(root, WARNED_SLOT) {
        Some(Value::Object(map)) => map,
        _ => Map::new(),
    };
    let session = if edit.session_id.is_empty() { "unknown" } else { edit.session_id };
    let key = format!("{session}:{lane_name}");
    if js_value::truthy(warned.get(&key)) {
        return None;
    }
    let cfg = with_lane(&read_broker_config(root, None, edit.env).ok()?, live.lane.as_deref());
    let pid = live.held.get("pid").map_or_else(|| "undefined".to_string(), js_value::string);
    let broker = jspath::join(Style::native(), &[edit.kit_root, "scripts", "broker", "broker.mjs"]);
    let text = [
        format!("broker: WARNING: a broker daemon (pid {pid}, {lane_name} lane, {}) is live, and this edit to a build input pauses its queue.", live.home),
        format!("  {} job(s) wait in that queue; none runs until the tree is committed, reverted or stashed.", list_queue(&cfg).len()),
        format!("  Prefer a patch through the broker (claude-kit:patch-worker). To hand-edit anyway, tell the orchestrator and run: node {broker} pause --root {root} (resume when done)"),
        "  `broker.mjs status` and wait name this session as the holder; orient raises it after 5 min.".to_string(),
        String::new(),
    ]
    .join("\n");
    warned.insert(key, Value::from(edit.now_ms));
    edit.turns.write(root, &Value::Object(warned), WARNED_SLOT);
    Some(text)
}

#[cfg(test)]
#[path = "broker_hand_edit_tests.rs"]
mod tests;
