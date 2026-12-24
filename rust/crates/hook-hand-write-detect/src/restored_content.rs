//! A source file a shell call changed is no hand write when git put it back (hooks/lib/restored-content.mjs): its content
//! equals HEAD's blob; or, in a call that runs git, a blob a reachable commit recorded for that path, or content the calling
//! session's own recent Edit or Write left that git's object store holds. A git segment is necessary and never enough.

use std::collections::{HashMap, HashSet};

use kit_base::exec::git_try;
use kit_base::{jstext, Env};
use kit_shell::judges::inert_command::leader_of;
use kit_shell::shell_segments::segments;
use kit_store::tickets::tool_write_ledger::tool_write_entries;
use kit_store::tool_writes::{hash_of, holds_last_tool_write, writer_session};
use kit_store::turn_state::TurnStore;
use serde_json::Value;

use crate::history_blobs::{blob_id, committed_path_content, head_blobs, variants};
use crate::restore_tree_call::restore_tree_call;

const RESTORE_WINDOW_MS: i64 = 30 * 60 * 1000;

/// The call whose changed files are asked about.
pub struct Restoring<'a> {
    pub turns: &'a TurnStore,
    pub root: &'a str,
    pub session: &'a str,
    /// The hook's own directory, where a restore-tree script path starts.
    pub cwd: &'a str,
    pub env: &'a Env,
    pub now_ms: i64,
}

fn runs_git(command: &str, cwd: &str, env: &Env) -> bool {
    segments(command, "").parts.iter().any(|part| leader_of(&part.text).eq_ignore_ascii_case("git") || restore_tree_call(&part.text, cwd, env))
}

/// True when git stores a blob of the bytes as they are, or with LF endings.
fn in_object_store(root: &str, bytes: &[Vec<u8>], env: &Env) -> bool {
    bytes.iter().take(2).any(|raw| {
        let kind = git_try(&["cat-file", "-t", &blob_id(raw)], root, env);
        kind.ok && jstext::trim(&kind.out) == "blob"
    })
}

fn session_hashes(call: &Restoring, rel: &str) -> HashSet<String> {
    tool_write_entries(call.turns, call.root, rel)
        .iter()
        .filter(|e| {
            e.get("c") == Some(&Value::Bool(true))
                && writer_session(e.get("w").and_then(Value::as_str).unwrap_or("")) == call.session
                && call.now_ms as f64 - e.get("ts").and_then(Value::as_f64).unwrap_or(0.0) <= RESTORE_WINDOW_MS as f64
        })
        .filter_map(|e| e.get("h").and_then(Value::as_str).map(str::to_string))
        .collect()
}

fn replays_own_write(call: &Restoring, rel: &str) -> bool {
    let bytes = variants(call.root, rel);
    if call.session.is_empty() || bytes.is_empty() {
        return false;
    }
    let recorded = session_hashes(call, rel);
    bytes.iter().any(|raw| recorded.contains(&hash_of(raw))) && in_object_store(call.root, &bytes, call.env)
}

/// True when `rel` holds what its latest confirmed Edit or Write left, of any writer, and git stores those bytes: a stash
/// pop or checkout put them back, whether this call ran it or another writer did while the call ran.
pub fn restores_last_tool_write(turns: &TurnStore, root: &str, rel: &str, env: &Env) -> bool {
    let bytes = variants(root, rel);
    !bytes.is_empty() && holds_last_tool_write(turns, root, rel) && in_object_store(root, &bytes, env)
}

/// The paths in `rels` that git restored.
pub fn restored_sources(call: &Restoring, rels: &[String], command: &str) -> HashSet<String> {
    let (root, env) = (call.root, call.env);
    let head: HashMap<String, String> = head_blobs(root, rels, env);
    let mut restored: HashSet<String> = rels
        .iter()
        .filter(|rel| head.get(*rel).is_some_and(|id| variants(root, rel).iter().take(2).any(|raw| blob_id(raw) == *id)))
        .cloned()
        .collect();
    if !runs_git(command, call.cwd, env) {
        return restored;
    }
    let rest: Vec<String> = rels.iter().filter(|rel| !restored.contains(*rel)).cloned().collect();
    restored.extend(committed_path_content(root, &rest, env));
    for rel in rels {
        if !restored.contains(rel) && replays_own_write(call, rel) {
            restored.insert(rel.clone());
        }
    }
    restored
}
