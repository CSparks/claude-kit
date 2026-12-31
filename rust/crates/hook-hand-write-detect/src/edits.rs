//! The second look at a file about to be named: whether an Edit or Write that landed while the call was compared left it.

use std::time::{Duration, SystemTime};

use hook_core::Call;
use kit_store::tickets::tool_write_ledger::{tool_write_entries, tool_write_hashes};
use kit_store::tool_writes::{content_hash_variants, same_writer_id, writer_id};
use kit_store::turn_state::TurnStore;
use serde_json::Value;

/// How long after its save an edit may still be unconfirmed.
const LANDING: Duration = Duration::from_secs(2);
/// Files asked about an edit under way: each costs one read of the ledger.
const UNDER_WAY_MAX: usize = 4;

/// True when another writer announced an edit of the file since the call began and has not confirmed it yet.
fn edit_under_way(turns: &TurnStore, root: &str, rel: &str, since_ms: i64, own: &str) -> bool {
    let entries = tool_write_entries(turns, root, rel);
    let writer = |entry: &Value| entry["w"].as_str().unwrap_or_default().to_string();
    entries.iter().enumerate().any(|(at, entry)| {
        let by = writer(entry);
        let ended = || entries[at + 1..].iter().any(|later| later["c"] == true && same_writer_id(&writer(later), &by));
        entry["c"] != true && entry["ts"].as_i64().is_some_and(|ts| ts >= since_ms) && !by.is_empty() && !same_writer_id(&by, own) && !ended()
    })
}

fn just_saved(root: &str, rel: &str) -> bool {
    let saved = kit_base::local_files::metadata(&format!("{root}/{rel}")).and_then(|meta| meta.modified());
    saved.is_ok_and(|at| SystemTime::now().duration_since(at).unwrap_or_default() <= LANDING)
}

fn is_named(command: &str, rel: &str) -> bool {
    command.to_lowercase().contains(&rel.rsplit('/').next().unwrap_or(rel).to_lowercase())
}

/// Takes out of `files` each one that holds a text the ledger lists, and each one this command does not name that another
/// writer's edit is landing in. The files are read before the ledger: an edit announces its text before it saves, so the
/// text of any save seen here is listed by then.
pub fn drop_landed_edits(root: &str, files: &mut Vec<String>, since_ms: i64, call: &Call) {
    if files.is_empty() {
        return;
    }
    let turns = tree_changes::turns_of(call);
    let texts: Vec<Vec<String>> = files.iter().map(|rel| content_hash_variants(root, rel)).collect();
    let known = tool_write_hashes(&turns, root);
    let mut texts = texts.into_iter();
    files.retain(|rel| {
        let text = texts.next().unwrap_or_default();
        !known.get(rel).is_some_and(|hashes| text.iter().any(|hash| hashes.contains(hash)))
    });
    let own = writer_id(call.payload.session_id(), &call.agent());
    let asked: Vec<String> = files.iter().filter(|rel| !is_named(call.payload.command(), rel) && just_saved(root, rel)).cloned().collect();
    if asked.len() <= UNDER_WAY_MAX {
        files.retain(|rel| !(asked.contains(rel) && edit_under_way(&turns, root, rel, since_ms, &own)));
    }
}
