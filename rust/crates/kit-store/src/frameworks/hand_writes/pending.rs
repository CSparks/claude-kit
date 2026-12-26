//! Which paths a commit may not carry yet (`pendingHandWrites` of hooks/lib/hand-writes.mjs). The tree comparison reads
//! the shell's snapshots, which live in the shell reader's crate, so the caller gives it as a `ShellTree`.

use std::cell::OnceCell;
use std::path::Path;

use kit_base::change_time::changed_ms;
use kit_base::jspath::{self, Style};
use serde_json::{json, Value};

use super::{append, ledger_of, snapshot_slot, Ledger};
use crate::tickets::tool_write_ledger::tool_write_entries;
use crate::tickets::tool_text::{hash_of, to_crlf, to_lf};
use crate::tool_writes::{holds_judged_content, last_save_was_tool_write};
use crate::turn_state::TurnStore;

/// How far behind a call's stamp a file it wrote may be dated.
const FILE_CLOCK_SLACK_MS: f64 = 1000.0;

/// When `rel` last changed by the file system's own record. A file that cannot be looked at counts as just changed.
fn changed_at(root: &str, rel: &str) -> f64 {
    changed_ms(Path::new(&jspath::join(Style::native(), &[root, rel]))).unwrap_or(f64::INFINITY)
}

/// What the commit takes for a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Staged {
    /// The working file, which the commit reads itself.
    WorkingFile,
    /// The index, which holds this blob.
    Blob(String),
    /// The index, which holds nothing for it.
    Absent,
}

/// True when the commit may take other bytes than the working file's: a staged blob that is not that file, as is, LF or
/// CRLF, or an entry that cannot be told.
fn staged_other<T: ShellTree>(tree: &T, root: &str, rel: &str) -> bool {
    let staged = match tree.staged(root, rel) {
        Ok(Staged::Blob(staged)) => staged,
        other => return other.is_err(),
    };
    let Ok(bytes) = std::fs::read(jspath::join(Style::native(), &[root, rel])) else { return true };
    let text = String::from_utf8_lossy(&bytes);
    let lf = to_lf(&text);
    ![bytes.as_slice(), lf.as_bytes(), to_crlf(&text).as_bytes()].iter().any(|content| blob_id(content) == staged)
}

/// Git's id of a file's content.
pub fn blob_id(content: &[u8]) -> String {
    let mut blob = format!("blob {}\0", content.len()).into_bytes();
    blob.extend_from_slice(content);
    hash_of(&blob)
}

// The longest a foreground shell call runs (ten minutes) and a minute more.
const RUNNING_CALL_MS: f64 = 11.0 * 60.0 * 1000.0;

/// What hooks/lib/shell-snapshot, shell-source-write and identical-renames answer.
pub trait ShellTree {
    /// The tree and ignore state now.
    type Now;
    /// `contentHashOf`: empty when the file cannot be hashed.
    fn content_hash(&self, root: &str, rel: &str) -> String;
    fn is_source(&self, path: &str) -> bool;
    /// None when git cannot answer; each comparison then asks for itself.
    fn now(&self, root: &str) -> Option<Self::Now>;
    /// `handWrittenSources` of a call's snapshot `state` (its `files`, `head` and `ignore`) against the tree.
    fn hand_written(&self, root: &str, state: &Value, now: Option<&Self::Now>) -> Result<Vec<String>, String>;
    /// What the commit takes for `rel`; an error for an entry that cannot be told or that git treats as unchanged.
    fn staged(&self, root: &str, rel: &str) -> Result<Staged, String>;
    /// `unmovedHandWrites`: the paths that are not byte-identical git renames.
    fn unmoved(&self, root: &str, paths: Vec<String>) -> Vec<String>;
}

struct Call {
    slot: String,
    state: Value,
    ts: f64,
}

struct Pending<'a, T: ShellTree> {
    turns: &'a TurnStore,
    root: &'a str,
    tree: &'a T,
    now: OnceCell<Option<T::Now>>,
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

impl<T: ShellTree> Pending<'_, T> {
    /// True when a tool write confirmed at or after `flagged_at` left exactly the file's content, and the same writer's
    /// pre-write had predicted that content.
    fn confirmed_since(&self, rel: &str, flagged_at: f64) -> bool {
        let hash = if flagged_at == 0.0 { String::new() } else { self.tree.content_hash(self.root, rel) };
        if hash.is_empty() {
            return false;
        }
        let mut entries = tool_write_entries(self.turns, self.root, rel);
        entries.retain(|e| e.get("h").and_then(Value::as_str) == Some(hash.as_str()));
        let confirmed = |e: &Value| e.get("c") == Some(&Value::Bool(true));
        entries.iter().any(|c| {
            confirmed(c)
                && c.get("ts").and_then(Value::as_f64).unwrap_or(0.0) >= flagged_at
                && entries.iter().any(|p| !confirmed(p) && p.get("w") == c.get("w"))
        })
    }

    /// The one release of a mark (KIT-T2366): the bytes the commit takes are read and are the working file's, and
    /// `cleared` finds those bytes judged, or never marked.
    fn released(&self, rel: &str, cleared: impl FnOnce() -> bool) -> bool {
        let missing = self.tree.staged(self.root, rel) == Ok(Staged::Absent);
        !missing && !staged_other(self.tree, self.root, rel) && cleared()
    }

    /// What `call` changed: (compared, paths). A snapshot that cannot be set against the tree finds nothing by itself
    /// (KIT-T2365): of `paths` only source counts that has other bytes staged, or that changed since the call began, with
    /// no tool write confirmed since and not as a judged tool write left it.
    fn changed_during(&self, call: &Call, paths: &[String]) -> (bool, Vec<String>) {
        let now = self.now.get_or_init(|| self.tree.now(self.root));
        let confirmed = |p: &str| self.confirmed_since(p, call.ts);
        if !truthy(call.state.get("failed")) {
            if let Ok(changed) = self.tree.hand_written(self.root, &call.state, now.as_ref()) {
                let settled = |p: &String| confirmed(p) && !(paths.contains(p) && staged_other(self.tree, self.root, p));
                return (true, changed.into_iter().filter(|p| !settled(p)).collect());
            }
        }
        let cleared = |p: &str| {
            changed_at(self.root, p) < call.ts - FILE_CLOCK_SLACK_MS || confirmed(p) || holds_judged_content(self.turns, self.root, p)
        };
        let suspect = |p: &&String| self.tree.is_source(p) && (staged_other(self.tree, self.root, p) || !cleared(p));
        (false, paths.iter().filter(suspect).cloned().collect())
    }

    /// The snapshots the session left of calls that can write: (old, young). Nothing can still be running an old one.
    fn left_snapshots(&self, session: &str, ledger: &Ledger, now_ms: i64) -> (Vec<Call>, Vec<Call>) {
        let is_old = |call: &Call| ledger.ended.contains(&call.slot) || now_ms as f64 - call.ts > RUNNING_CALL_MS;
        let mut old = Vec::new();
        let mut young = Vec::new();
        for (slot, state) in self.turns.read_slots(self.root, &snapshot_slot(session, "")) {
            let ts = state.get("ts").and_then(Value::as_f64).unwrap_or(0.0);
            let call = Call { slot, state, ts };
            if ledger.refused.contains(&call.slot) {
                self.turns.clear(self.root, &call.slot);
                continue;
            }
            // A snapshot with no stamp is a reader's: it holds nothing and goes once old.
            let stamped = call.state.get("canWrite") == Some(&Value::Bool(true)) || ledger.ended.contains(&call.slot);
            match (stamped, is_old(&call)) {
                (true, true) => old.push(call),
                (true, false) => young.push(call),
                (false, true) => self.turns.clear(self.root, &call.slot),
                (false, false) => {}
            }
        }
        (old, young)
    }

    /// Compares each old unjudged call once: what it changed becomes a flag of its own, saved before its snapshot is
    /// dropped. A snapshot that cannot be compared is kept, and the paths it holds are returned.
    fn settle(&self, session: &str, old: &[Call], paths: &[String], now_ms: i64) -> Vec<String> {
        let mut held = Vec::new();
        for call in old {
            let (compared, changed) = self.changed_during(call, paths);
            if !compared {
                held.extend(changed);
                continue;
            }
            append(self.turns, self.root, session, changed.iter().map(|p| json!({ "p": p, "ts": now_ms, "o": call.slot, "u": true })));
            self.turns.clear(self.root, &call.slot);
        }
        held
    }
}

/// The paths among `paths` (repo-relative, `/`) that the commit gives content, not identical renames, and held: flagged,
/// or changed since a snapshot left with no Post, and not released.
pub fn pending_hand_writes<T: ShellTree>(turns: &TurnStore, root: &str, session: &str, paths: &[String], tree: &T, now_ms: i64) -> Vec<String> {
    if session.is_empty() {
        return Vec::new();
    }
    let pending = Pending { turns, root, tree, now: OnceCell::new() };
    let before = ledger_of(turns, root, session);
    let (old, young) = pending.left_snapshots(session, &before, now_ms);
    let mut running = pending.settle(session, &old, paths, now_ms);
    let ledger = if old.is_empty() { before } else { ledger_of(turns, root, session) };
    // Only a path with neither a working file nor a staged blob is a deletion.
    let present: Vec<String> = paths
        .iter()
        .filter(|p| {
            Path::new(&jspath::join(Style::native(), &[root, p])).exists()
                || !matches!(tree.staged(root, p), Ok(Staged::WorkingFile | Staged::Absent))
        })
        .cloned()
        .collect();
    for call in &young {
        running.extend(pending.changed_during(call, &present).1);
    }
    let held: Vec<String> = present
        .into_iter()
        .filter(|path| {
            let flagged_at = ledger.owners(path).map(|owners| owners.iter().map(|(_, f)| f.ts).fold(f64::NEG_INFINITY, f64::max));
            let judged = || flagged_at.is_some_and(|at| pending.confirmed_since(path, at)) || last_save_was_tool_write(turns, root, path);
            (running.contains(path) || flagged_at.is_some()) && !pending.released(path, judged)
        })
        .collect();
    // A rename is judged by the working tree, so it releases nothing staged otherwise.
    let kept = tree.unmoved(root, held.clone());
    held.into_iter().filter(|path| kept.contains(path) || staged_other(tree, root, path)).collect()
}
