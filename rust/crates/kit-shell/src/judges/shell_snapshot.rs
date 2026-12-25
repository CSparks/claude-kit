//! The effect of one shell call on a repo's working tree (hooks/lib/shell-snapshot.mjs): every dirty path with its mtime
//! and size (and a content hash for source), taken before the call and compared after it.

use std::collections::HashSet;

use kit_base::exec::{git, git_try};
use kit_base::jspath::{join, Style};
use kit_base::jstext;
use kit_base::stat_cache::mtime_ms;
use kit_base::Env;
use kit_store::ignore_state::{capture_ignore, new_ignored_sources, Capture, Snapshot, SourceTests};
use kit_store::tool_writes::hash_of;
use serde_json::{Map, Value};

use crate::source_path::{is_generated_path, is_source_path};

use super::inert_command::{is_inert_command, InertCall};

const ENTRIES_MAX: usize = 5000;
const MIN_ENTRY_LENGTH: usize = 4;
const HASH_MAX_BYTES: u64 = 1 << 20;
const FAILURE_SHOWN: usize = 200;

/// The signature of a path that is not on disk.
pub const GONE: &str = "gone";

/// The content hash of `rel` as it sits on disk now, empty when it is missing or too large to hash.
pub fn content_hash_of(root: &str, rel: &str) -> String {
    let path = join(Style::native(), &[root, rel]);
    match std::fs::metadata(&path) {
        Ok(meta) if meta.len() <= HASH_MAX_BYTES => std::fs::read(&path).map_or_else(|_| String::new(), |b| hash_of(&b)),
        _ => String::new(),
    }
}

/// Size and content hash for a source file; mtime and size for any other, or one too large to hash.
fn signature(root: &str, rel: &str, env: &Env) -> String {
    let Ok(meta) = std::fs::metadata(join(Style::native(), &[root, rel])) else { return GONE.to_string() };
    let hash = if is_source_path(rel, env) { content_hash_of(root, rel) } else { String::new() };
    if hash.is_empty() {
        format!("{}:{}", jstext::number_text(mtime_ms(&meta)), meta.len())
    } else {
        format!("{}:{hash}", meta.len())
    }
}

/// `{ relPath: signature }`, capped. An `Err` is a `git status` that failed: an empty snapshot would name nothing.
pub fn snapshot_dirty(root: &str, env: &Env) -> Result<Map<String, Value>, String> {
    let status = git_try(&["status", "--porcelain=v1", "-z", "--untracked-files=all"], root, env);
    if !status.ok {
        let said = jstext::trim(&status.out).encode_utf16().take(FAILURE_SHOWN).collect::<Vec<_>>();
        return Err(format!("git status failed in {root}: {}", String::from_utf16_lossy(&said)));
    }
    let mut snap = Map::new();
    let mut entries = status.out.split('\0');
    let mut count = 0;
    while count < ENTRIES_MAX {
        let Some(entry) = entries.next() else { break };
        if entry.encode_utf16().count() < MIN_ENTRY_LENGTH {
            continue;
        }
        if entry.chars().take(2).any(|c| c == 'R' || c == 'C') {
            entries.next();
        }
        let rel = entry.get(3..).unwrap_or("");
        snap.insert(rel.to_string(), signature(root, rel, env).into());
        count += 1;
    }
    Ok(snap)
}

/// The commit HEAD names, empty outside a repo.
pub fn head_of(root: &str, env: &Env) -> String {
    jstext::trim(&git(&["rev-parse", "--verify", "-q", "HEAD"], root, env)).to_string()
}

fn landed_since(root: &str, head_before: &str, env: &Env) -> HashSet<String> {
    let now = head_of(root, env);
    if head_before.is_empty() || now.is_empty() || now == head_before {
        return HashSet::new();
    }
    let out = git(&["diff", "--name-only", "-z", head_before, &now], root, env);
    out.split('\0').filter(|p| !p.is_empty()).map(str::to_string).collect()
}

/// Paths created, modified, deleted or reverted since `before`; a path a HEAD move since `head_before` committed and
/// that is clean now is the landing's.
pub fn changed_since(
    root: &str,
    before: &Map<String, Value>,
    head_before: &str,
    after: &Map<String, Value>,
    env: &Env,
) -> Vec<String> {
    let landed = landed_since(root, head_before, env);
    let added = before.keys().filter(|rel| !after.contains_key(*rel));
    after
        .keys()
        .chain(added)
        .filter(|rel| !(landed.contains(*rel) && !after.contains_key(*rel)))
        .filter(|rel| {
            let now = after.get(*rel).cloned().unwrap_or_else(|| signature(root, rel, env).into());
            before.get(*rel) != Some(&now)
        })
        .cloned()
        .collect()
}

/// `buildOutputJudge` of hooks/lib/build-output.mjs, which lives above this crate: given whether a build-tree marker
/// stands, answers whether a path is build output. An ignore rule exempts nothing.
pub type OutputJudge<'a> = &'a dyn Fn(&dyn Fn(&str) -> bool, &str) -> bool;

pub struct HandWritten<'a> {
    pub call: InertCall<'a>,
    /// The snapshot taken before the command.
    pub before: &'a Map<String, Value>,
    pub command: &'a str,
    pub head_before: &'a str,
    pub ignore_before: Option<&'a Snapshot>,
    /// The call is already known to be able to write a source file.
    pub can_write: bool,
    pub after: Option<&'a Map<String, Value>>,
    pub captured: Option<&'a Capture>,
    pub output_of: OutputJudge<'a>,
}

/// Created or changed hand-authored source paths still on disk, none of it build output.
pub fn hand_written_sources(request: &HandWritten) -> Result<Vec<String>, String> {
    let InertCall { root, env, .. } = request.call;
    if !request.can_write && is_inert_command(request.command, &request.call) {
        return Ok(Vec::new());
    }
    let taken;
    let after = match request.after {
        Some(after) => after,
        None => {
            taken = snapshot_dirty(root, env)?;
            &taken
        }
    };
    let changed = changed_since(root, request.before, request.head_before, after, env);
    let changed_set: HashSet<&str> = changed.iter().map(String::as_str).collect();
    let marker_stands = |marker: &str| request.before.contains_key(marker) && !changed_set.contains(marker);
    let ignored = request.ignore_before.map_or_else(Vec::new, |before| {
        let fresh;
        let current = match request.captured {
            Some(captured) => captured,
            None => {
                fresh = capture_ignore(root, env);
                &fresh
            }
        };
        let tests = SourceTests {
            is_source: &|path| is_source_path(path, env),
            is_generated: &|path| is_generated_path(path, env),
        };
        new_ignored_sources(root, before, current, &tests, env)
    });
    let mut seen = HashSet::new();
    Ok(changed
        .iter()
        .chain(&ignored)
        .filter(|rel| seen.insert(rel.as_str()))
        .filter(|rel| {
            is_source_path(rel, env) && signature(root, rel, env) != GONE && !(request.output_of)(&marker_stands, rel)
        })
        .cloned()
        .collect())
}
