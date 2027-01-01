//! The second look at a file about to be named: whether an Edit or Write that landed while the call was compared left it.

use std::time::{Duration, SystemTime};

use hook_core::Call;
use kit_store::tickets::tool_write_ledger::{tool_write_entries, tool_write_hashes};
use kit_store::tool_writes::{content_hash_variants, same_writer_id, writer_id};
use serde_json::Value;

/// How long after its save an edit may still be unconfirmed.
const LANDING: Duration = Duration::from_secs(2);
/// Files asked about an edit under way: each costs one read of the ledger.
const UNDER_WAY_MAX: usize = 4;

/// What the ledger says of the text a file holds.
#[derive(PartialEq)]
enum Left {
    /// An edit left it and confirmed it.
    ByAnEdit,
    /// An edit announced it, or one of another writer is under way: whose it is shows once that edit is confirmed.
    Open,
    ByNoEdit,
}

/// True when an edit confirmed one of the hashes `text`, and the file then still held what the edit was told to write.
fn is_confirmed(entries: &[Value], text: &[String]) -> bool {
    entries.iter().any(|entry| entry["c"] == true && entry["f"] != true && entry["h"].as_str().is_some_and(|hash| text.iter().any(|own| own == hash)))
}

/// True when another writer announced an edit since the call began and has not confirmed it yet.
fn is_under_way(entries: &[Value], since_ms: i64, own: &str) -> bool {
    let writer = |entry: &Value| entry["w"].as_str().unwrap_or_default().to_string();
    entries.iter().enumerate().any(|(at, entry)| {
        let by = writer(entry);
        let ended = || entries[at + 1..].iter().any(|later| later["c"] == true && same_writer_id(&writer(later), &by));
        entry["c"] != true && entry["ts"].as_i64().is_some_and(|ts| ts >= since_ms) && !by.is_empty() && !same_writer_id(&by, own) && !ended()
    })
}

/// A file dated later than now does not count: the date says nothing of when it was saved.
fn just_saved(root: &str, rel: &str) -> bool {
    let saved = kit_base::local_files::metadata(&format!("{root}/{rel}")).and_then(|meta| meta.modified());
    saved.is_ok_and(|at| SystemTime::now().duration_since(at).is_ok_and(|age| age <= LANDING))
}

fn is_named(command: &str, rel: &str) -> bool {
    command.to_lowercase().contains(&rel.rsplit('/').next().unwrap_or(rel).to_lowercase())
}

/// Takes out of `files` each one an edit may have left, and returns those of them no confirmed edit accounts for yet. The
/// caller holds these without blame; the commit lets one go once a confirmed edit left exactly its text. The files are
/// read before the ledger: an edit announces its text before it saves, so the text of any save seen here is listed by then.
pub fn take_landed_edits(root: &str, files: &mut Vec<String>, since_ms: i64, call: &Call) -> Vec<String> {
    if files.is_empty() {
        return Vec::new();
    }
    let turns = tree_changes::turns_of(call);
    let texts: Vec<Vec<String>> = files.iter().map(|rel| content_hash_variants(root, rel)).collect();
    let known = tool_write_hashes(&turns, root);
    let own = writer_id(call.payload.session_id(), &call.agent());
    let is_listed = |rel: &str, text: &[String]| known.get(rel).is_some_and(|hashes| text.iter().any(|hash| hashes.contains(hash)));
    let may_be_landing = |rel: &str| !is_named(call.payload.command(), rel) && just_saved(root, rel);
    let asked = files.iter().zip(&texts).filter(|(rel, text)| !is_listed(rel, text) && may_be_landing(rel)).count();
    let judge = |rel: &str, text: &[String]| {
        let entries = || tool_write_entries(&turns, root, rel);
        if is_listed(rel, text) {
            return if is_confirmed(&entries(), text) { Left::ByAnEdit } else { Left::Open };
        }
        let landing = asked <= UNDER_WAY_MAX && may_be_landing(rel) && is_under_way(&entries(), since_ms, &own);
        if landing { Left::Open } else { Left::ByNoEdit }
    };
    let mut open = Vec::new();
    let mut texts = texts.iter();
    files.retain(|rel| {
        let left = judge(rel, texts.next().map(Vec::as_slice).unwrap_or_default());
        if left == Left::Open {
            open.push(rel.clone());
        }
        left == Left::ByNoEdit
    });
    open
}
