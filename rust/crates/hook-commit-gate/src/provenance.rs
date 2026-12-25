//! Report only (hooks/lib/staged-provenance.mjs): of an allowed commit's source files, those whose bytes no tool write,
//! reachable commit, staged rename or merge accounts for are logged in the turn state. Nothing is refused or said.

use std::collections::{HashMap, HashSet};

use kit_base::exec::{git_try, run_status};
use kit_shell::source_path::is_source_path;
use kit_store::exclusions::path_excluded;
use kit_store::tickets::tool_text::hash_of;
use kit_store::tickets::tool_write_ledger::tool_write_hashes;
use kit_store::tool_writes::staged_renames;
use kit_store::turn_state::TurnStore;
use serde_json::json;

use crate::gate::Repo;

const SLOT: &str = "staged-provenance";
const MAX_BYTES: usize = 1 << 20;

struct Judged {
    rel: String,
    /// The bytes the commit takes as they are, with LF and with CRLF endings.
    readings: Vec<Vec<u8>>,
    index_differs: bool,
}

fn blob_id(bytes: &[u8]) -> String {
    let mut object = format!("blob {}\0", bytes.len()).into_bytes();
    object.extend_from_slice(bytes);
    hash_of(&object)
}

fn endings(raw: Vec<u8>) -> Vec<Vec<u8>> {
    let lf = String::from_utf8_lossy(&raw).replace("\r\n", "\n");
    let crlf = lf.replace('\n', "\r\n").into_bytes();
    vec![raw, lf.into_bytes(), crlf]
}

fn literal(repo: &Repo, args: &[&str], rels: &[&str]) -> String {
    let mut all = vec!["--literal-pathspecs"];
    all.extend_from_slice(args);
    all.push("--");
    all.extend_from_slice(rels);
    let done = git_try(&all, repo.root, repo.env);
    if done.ok { done.out } else { String::new() }
}

/// `None` for a deletion, a file over the size cap or one that is no regular file.
fn judged(repo: &Repo, rel: &str, id: Option<&String>, from_worktree: bool) -> Option<Judged> {
    let path = format!("{}/{rel}", repo.root);
    let disk = std::fs::metadata(&path).ok().filter(|m| m.len() <= MAX_BYTES as u64).and_then(|_| std::fs::read(&path).ok());
    let disk = disk.map(endings).unwrap_or_default();
    let on_disk = from_worktree || id.is_some_and(|id| disk.iter().take(2).any(|b| blob_id(b) == *id));
    let readings = if on_disk {
        disk
    } else {
        let staged = git_try(&["cat-file", "blob", id?], repo.root, repo.env);
        if !staged.ok || staged.out.len() > MAX_BYTES {
            return None;
        }
        endings(staged.out.into_bytes())
    };
    (!readings.is_empty()).then(|| Judged { rel: rel.to_string(), readings, index_differs: !on_disk })
}

/// Of `wanted` as `(file, path)`, the files whose bytes some reachable commit holds at that path.
fn in_history<'f>(repo: &Repo, wanted: &[(&'f Judged, &str)]) -> HashSet<&'f str> {
    if wanted.is_empty() {
        return HashSet::new();
    }
    let flags = ["log", "HEAD", "--branches", "--tags", "--remotes", "--no-renames", "-m", "--format=", "--raw", "--no-abbrev", "-z"];
    let paths: Vec<&str> = wanted.iter().map(|(_, path)| *path).collect();
    let log = literal(repo, &flags, &paths);
    let mut recorded: HashMap<&str, HashSet<&str>> = HashMap::new();
    let mut parts = log.split('\0');
    while let Some(part) = parts.next() {
        let Some(meta) = part.trim_start_matches('\n').strip_prefix(':') else { continue };
        let (Some(id), Some(path)) = (meta.split(' ').nth(3), parts.next()) else { continue };
        recorded.entry(path).or_default().insert(id);
    }
    wanted
        .iter()
        .filter(|(file, path)| recorded.get(path).is_some_and(|ids| file.readings.iter().any(|b| ids.contains(blob_id(b).as_str()))))
        .map(|(file, _)| file.rel.as_str())
        .collect()
}

/// The regular files of `rels` in git's own merge of HEAD and MERGE_HEAD, by path.
fn merged(repo: &Repo, rels: &[&str]) -> HashMap<String, String> {
    if !git_try(&["rev-parse", "-q", "--verify", "MERGE_HEAD"], repo.root, repo.env).ok {
        return HashMap::new();
    }
    let merge = run_status("git", &["merge-tree", "--write-tree", "HEAD", "MERGE_HEAD"], repo.root, repo.env);
    if merge.code > 1 {
        return HashMap::new();
    }
    let mut args = vec!["ls-tree", "-z", merge.out.split('\n').next().unwrap_or(""), "--"];
    args.extend_from_slice(rels);
    let listed = git_try(&args, repo.root, repo.env);
    let entries = if listed.ok { listed.out } else { String::new() };
    entries
        .split('\0')
        .filter_map(|entry| {
            let (meta, path) = entry.split_once('\t')?;
            Some((path.to_string(), meta.split(' ').nth(2)?.to_string()))
        })
        .collect()
}

fn unaccounted<'f>(repo: &Repo, turns: &TurnStore, files: &'f [Judged]) -> Vec<&'f Judged> {
    let ledger = tool_write_hashes(turns, repo.root);
    let recorded = |file: &Judged, path: &str| ledger.get(path).is_some_and(|held| file.readings.iter().any(|b| held.contains(&hash_of(b))));
    let mut left: Vec<&Judged> = files.iter().filter(|f| !recorded(f, &f.rel)).collect();
    if left.is_empty() {
        return left;
    }
    let committed = in_history(repo, &left.iter().map(|f| (*f, f.rel.as_str())).collect::<Vec<_>>());
    left.retain(|f| !committed.contains(f.rel.as_str()));
    if left.is_empty() {
        return left;
    }
    let renames = staged_renames(repo.root, repo.env);
    let sources: Vec<(&Judged, &str)> = left.iter().filter_map(|f| Some((*f, renames.get(&f.rel)?.as_str()))).collect();
    let moved = in_history(repo, &sources);
    left.retain(|f| !moved.contains(f.rel.as_str()) && !renames.get(&f.rel).is_some_and(|from| recorded(f, from)));
    if left.is_empty() {
        return left;
    }
    let merged = merged(repo, &left.iter().map(|f| f.rel.as_str()).collect::<Vec<_>>());
    left.retain(|f| !merged.get(&f.rel).is_some_and(|id| f.readings.iter().any(|b| blob_id(b) == *id)));
    left
}

pub fn log(repo: &Repo, turns: &TurnStore, paths: &[String], from_worktree: &dyn Fn(&str) -> bool, session: &str, now_ms: i64) {
    let sources: Vec<&str> = paths
        .iter()
        .map(String::as_str)
        .filter(|rel| is_source_path(rel, repo.env) && !path_excluded(repo.root, "source-shell-write", rel))
        .collect();
    if sources.is_empty() {
        return;
    }
    let listing = literal(repo, &["ls-files", "-s", "-z"], &sources);
    let ids: HashMap<&str, String> = listing
        .split('\0')
        .filter_map(|entry| {
            let (meta, path) = entry.split_once('\t')?;
            let mut cells = meta.split(' ');
            let (mode, id, stage) = (cells.next()?, cells.next()?, cells.next()?);
            (matches!(mode, "100644" | "100755") && stage == "0").then(|| (path, id.to_string()))
        })
        .collect();
    let files: Vec<Judged> = sources.iter().filter_map(|rel| judged(repo, rel, ids.get(rel), from_worktree(rel))).collect();
    if files.is_empty() {
        return;
    }
    let refused: Vec<_> = unaccounted(repo, turns, &files)
        .into_iter()
        .map(|f| json!({ "path": f.rel, "reason": if f.index_differs { "index-differs" } else { "unrecorded" }, "blob": blob_id(&f.readings[0]) }))
        .collect();
    turns.append_record(repo.root, SLOT, &json!({ "ts": now_ms, "session": session, "judged": files.len(), "refused": refused }));
}
