//! Bounds the accepted-writes ledger. A guard reads an old entry only for a file whose change no commit holds yet: one
//! git lists as changed or untracked, or one a stash keeps. Entries of the last week are all kept.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};

use kit_base::exec::git_try;
use kit_base::Env;
use serde_json::{json, Value};

use super::tool_write_ledger::SLOT;
use crate::turn_state::TurnStore;

/// Below this size a ledger is left alone.
pub const COMPACT_AT_BYTES: u64 = 4 << 20;
pub const RETAIN_MS: i64 = 7 * 24 * 60 * 60 * 1000;
/// Holds the size the next run is measured from, so a ledger that stays large is not rewritten at every edit.
const MARK_SLOT: &str = "toolwrites-compacted";

/// The lower-cased paths of the changes no commit holds; `None` when git cannot say.
fn uncommitted(root: &str, env: &Env) -> Option<HashSet<String>> {
    let listings: [&[&str]; 2] = [&["status", "--porcelain", "-z", "-uall"], &["stash", "list", "--name-only", "--format=", "-z"]];
    let mut held = HashSet::new();
    for listing in listings {
        let ran = git_try(listing, root, env);
        if !ran.ok {
            return None;
        }
        for field in ran.out.split(['\0', '\n']).filter(|field| !field.is_empty()) {
            // A status field leads with two state letters and a space; a rename's source and a stash name do not.
            if field.as_bytes().get(2) == Some(&b' ') {
                held.extend(field.get(3..).map(str::to_lowercase));
            }
            held.insert(field.to_lowercase());
        }
    }
    Some(held)
}

/// Rewrites the ledger of `root` without the entries no guard reads, once it has outgrown its mark. A failure leaves it
/// as it was.
pub fn compact_tool_writes(turns: &TurnStore, root: &str, now_ms: i64, env: &Env) {
    if turns.dry_run {
        return;
    }
    let Some(path) = turns.records_path(false, root, SLOT) else { return };
    let size = fs::metadata(&path).map_or(0, |meta| meta.len());
    let mark = turns.read(root, MARK_SLOT).and_then(|state| state.get("bytes").and_then(Value::as_u64)).unwrap_or(0);
    if size <= COMPACT_AT_BYTES.max(mark.saturating_mul(2)) {
        return;
    }
    // Marked first, so writers running beside this one leave the run to it.
    turns.write(root, &json!({ "bytes": size }), MARK_SLOT);
    let Some(held) = uncommitted(root, env) else { return };
    let Ok(bytes) = fs::read(&path) else { return };
    let needed = |line: &&str| {
        serde_json::from_str::<Value>(line).is_ok_and(|entry| {
            let recent = entry.get("ts").and_then(Value::as_i64).is_some_and(|ts| now_ms - ts < RETAIN_MS);
            recent || entry.get("p").and_then(Value::as_str).is_some_and(|p| held.contains(&p.to_lowercase()))
        })
    };
    let kept: String = String::from_utf8_lossy(&bytes).split('\n').filter(needed).flat_map(|line| [line, "\n"]).collect();
    let rewritten = format!("{path}.{}.tmp", std::process::id());
    let replace = || -> std::io::Result<()> {
        let mut options = OpenOptions::new();
        let mut out = crate::turn_state::open_private(options.write(true).create(true).truncate(true)).open(&rewritten)?;
        out.write_all(kept.as_bytes())?;
        // What other writers appended while this one sorted.
        let mut live = fs::File::open(&path)?;
        live.seek(SeekFrom::Start(bytes.len() as u64))?;
        let mut late = Vec::new();
        live.read_to_end(&mut late)?;
        out.write_all(&late)?;
        drop((live, out));
        fs::rename(&rewritten, &path)
    };
    if replace().is_ok() {
        turns.write(root, &json!({ "bytes": kept.len() }), MARK_SLOT);
    } else {
        // Nothing to remove when the file was never made.
        let _ = fs::remove_file(&rewritten);
    }
}
