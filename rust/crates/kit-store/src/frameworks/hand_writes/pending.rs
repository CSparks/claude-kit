//! Which marked paths a commit may not carry yet (`pendingHandWrites` of hooks/lib/hand-writes.mjs). The check stops a
//! shell write reaching a commit unnoticed. It is not a barrier against someone set on evading it.
//!
//! It starts from the marked paths, never from what the commit is said to take: a marked path is released only when its
//! staged blob and its working file both are what a judged Edit or Write left (KIT-T2366). The tree comparison reads the
//! shell's snapshots, which live in the shell reader's crate, so the caller gives it as a `ShellTree`.

use std::cell::OnceCell;
use std::io::ErrorKind;
use std::path::Path;

use kit_base::change_time::changed_ms;
use kit_base::jspath::{self, Style};
use serde_json::{json, Value};

use super::{append, ledger_of, snapshot_slot, Ledger};
use crate::tickets::tool_write_ledger::ToolWrites;
use crate::tickets::tool_text::{hash_of, to_crlf, to_lf};
use crate::tool_writes::holds_judged_content;
use crate::turn_state::TurnStore;

/// How far behind a call's stamp a file it wrote may be dated.
const FILE_CLOCK_SLACK_MS: f64 = 1000.0;

// The longest a foreground shell call runs (ten minutes) and a minute more.
const RUNNING_CALL_MS: f64 = 11.0 * 60.0 * 1000.0;

/// Git's id of a file's content.
pub fn blob_id(content: &[u8]) -> String {
    let mut blob = format!("blob {}\0", content.len()).into_bytes();
    blob.extend_from_slice(content);
    hash_of(&blob)
}

/// True when `blob` is `bytes` as they are, or with LF or CRLF endings.
fn is_blob_of(blob: &str, bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    let lf = to_lf(&text);
    [bytes, lf.as_bytes(), to_crlf(&text).as_bytes()].iter().any(|content| blob_id(content) == blob)
}

/// What hooks/lib/shell-snapshot, shell-source-write and identical-renames answer, and what git holds. An error says the
/// index or the tree could not be read.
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
    /// The staged blob of `rel`, None when the index holds nothing for it.
    fn staged(&self, root: &str, rel: &str) -> Result<Option<String>, String>;
    /// The blob of `rel` in HEAD.
    fn committed(&self, root: &str, rel: &str) -> Result<Option<String>, String>;
    /// Every path of the tree that differs from HEAD or the index, untracked ones included.
    fn changed_paths(&self, root: &str) -> Result<Vec<String>, String>;
    /// `unmovedHandWrites`: the paths that are not byte-identical git renames.
    fn unmoved(&self, root: &str, paths: Vec<String>) -> Vec<String>;
}

/// True when the index holds bytes for `rel` that are neither the working file's nor HEAD's: something staged them.
pub fn index_holds_other<T: ShellTree>(tree: &T, root: &str, rel: &str) -> Result<bool, String> {
    let Some(staged) = tree.staged(root, rel)? else { return Ok(false) };
    if std::fs::read(jspath::join(Style::native(), &[root, rel])).is_ok_and(|bytes| is_blob_of(&staged, &bytes)) {
        return Ok(false);
    }
    Ok(tree.committed(root, rel)?.as_ref() != Some(&staged))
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
    /// The tool writes of the root, read once when a path is first asked of.
    writes: OnceCell<ToolWrites>,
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
    fn file(&self, rel: &str) -> String {
        jspath::join(Style::native(), &[self.root, rel])
    }

    fn writes_of(&self, rel: &str) -> &[Value] {
        self.writes.get_or_init(|| ToolWrites::read(self.turns, self.root)).entries(rel)
    }

    fn holds_judged(&self, rel: &str) -> bool {
        holds_judged_content(self.writes_of(rel), self.root, rel)
    }

    /// True when a tool write confirmed at or after `flagged_at` left exactly the file's content, and the same writer's
    /// pre-write had predicted that content.
    fn confirmed_since(&self, rel: &str, flagged_at: f64) -> bool {
        let hash = if flagged_at == 0.0 { String::new() } else { self.tree.content_hash(self.root, rel) };
        if hash.is_empty() {
            return false;
        }
        let entries: Vec<&Value> = self.writes_of(rel).iter().filter(|e| e.get("h").and_then(Value::as_str) == Some(hash.as_str())).collect();
        let confirmed = |e: &Value| e.get("c") == Some(&Value::Bool(true));
        entries.iter().any(|c| {
            confirmed(c)
                && c.get("ts").and_then(Value::as_f64).unwrap_or(0.0) >= flagged_at
                && entries.iter().any(|p| !confirmed(p) && p.get("w") == c.get("w"))
        })
    }

    fn staged_other(&self, rel: &str) -> Result<bool, String> {
        index_holds_other(self.tree, self.root, rel)
    }

    /// The one release of a marked path: the working file and the index hold the same content, which a judged write left
    /// or the last commit has, or there is neither.
    fn released(&self, rel: &str, flagged_at: Option<f64>) -> Result<bool, String> {
        let working = match std::fs::read(self.file(rel)) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(_) => return Ok(false),
        };
        Ok(match (working, self.tree.staged(self.root, rel)?) {
            (None, None) => true,
            (Some(bytes), Some(staged)) if is_blob_of(&staged, &bytes) => {
                flagged_at.is_some_and(|at| self.confirmed_since(rel, at))
                    || self.holds_judged(rel)
                    || self.tree.committed(self.root, rel)?.as_ref() == Some(&staged)
            }
            _ => false,
        })
    }

    /// What `call` changed: (compared, paths). A snapshot that cannot be set against the tree finds nothing by itself
    /// (KIT-T2365): of `paths` only source counts that has other bytes staged, or whose working file changed since the
    /// call began, with no tool write confirmed since and not as a judged tool write left it.
    fn changed_during(&self, call: &Call, paths: &[String]) -> Result<(bool, Vec<String>), String> {
        let now = self.now.get_or_init(|| self.tree.now(self.root));
        let confirmed = |p: &str| self.confirmed_since(p, call.ts);
        let mut found = Vec::new();
        if !truthy(call.state.get("failed")) {
            if let Ok(changed) = self.tree.hand_written(self.root, &call.state, now.as_ref()) {
                for path in changed {
                    if !confirmed(&path) || self.staged_other(&path)? {
                        found.push(path);
                    }
                }
                return Ok((true, found));
            }
        }
        let written = |p: &str| {
            // A file that cannot be looked at counts as just changed, one that is gone as not written.
            let file = self.file(p);
            let changed = changed_ms(Path::new(&file)).unwrap_or(f64::INFINITY);
            Path::new(&file).exists()
                && changed >= call.ts - FILE_CLOCK_SLACK_MS
                && !confirmed(p)
                && !self.holds_judged(p)
        };
        for path in paths.iter().filter(|p| self.tree.is_source(p)) {
            if self.staged_other(path)? || written(path) {
                found.push(path.clone());
            }
        }
        Ok((false, found))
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
    fn settle(&self, session: &str, old: &[Call], paths: &[String], now_ms: i64) -> Result<Vec<String>, String> {
        let mut held = Vec::new();
        for call in old {
            let (compared, changed) = self.changed_during(call, paths)?;
            if !compared {
                held.extend(changed);
                continue;
            }
            append(self.turns, self.root, session, changed.iter().map(|p| json!({ "p": p, "ts": now_ms, "o": call.slot, "u": true })));
            self.turns.clear(self.root, &call.slot);
        }
        Ok(held)
    }
}

/// The marked paths (repo-relative, `/`) that are not released, identical renames left out: each flagged, or found
/// changed by a snapshot left with no Post. An error says why git's side of them could not be read.
pub fn pending_hand_writes<T: ShellTree>(turns: &TurnStore, root: &str, session: &str, tree: &T, now_ms: i64) -> Result<Vec<String>, String> {
    if session.is_empty() {
        return Ok(Vec::new());
    }
    let pending = Pending { turns, root, tree, now: OnceCell::new(), writes: OnceCell::new() };
    let before = ledger_of(turns, root, session);
    let (old, young) = pending.left_snapshots(session, &before, now_ms);
    let paths = if old.is_empty() && young.is_empty() { Vec::new() } else { tree.changed_paths(root)? };
    let mut running = pending.settle(session, &old, &paths, now_ms)?;
    for call in &young {
        running.extend(pending.changed_during(call, &paths)?.1);
    }
    let ledger = if old.is_empty() { before } else { ledger_of(turns, root, session) };
    let mut marked: Vec<&String> = ledger.flags.iter().map(|(path, _)| path).collect();
    for path in &running {
        if !marked.contains(&path) {
            marked.push(path);
        }
    }
    let mut held = Vec::new();
    for path in marked {
        let flagged_at = ledger.owners(path).map(|owners| owners.iter().map(|(_, f)| f.ts).fold(f64::NEG_INFINITY, f64::max));
        if !pending.released(path, flagged_at)? {
            held.push(path.clone());
        }
    }
    // A rename is judged by the working tree, so it releases nothing staged otherwise.
    let kept = tree.unmoved(root, held.clone());
    let mut out = Vec::new();
    for path in held {
        if kept.contains(&path) || pending.staged_other(&path)? {
            out.push(path);
        }
    }
    Ok(out)
}
