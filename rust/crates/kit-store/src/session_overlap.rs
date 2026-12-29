//! The per-file test of two sessions writing one checkout (hooks/lib/session-overlap.mjs). A git or registry read that
//! fails keeps a claim; it never reads as "nothing changed".

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use kit_base::exec::git_try;
use kit_base::repo_fs::common_git_dir;
use kit_base::{jstext, Env};
use serde_json::Value;

use crate::checkout_holder::{Entry, Holders};
use crate::frameworks::path_overlap::overlaps;
use crate::frameworks::turn_writes::{head_of, session_sure_heads, session_write_heads, session_writes};
use crate::turn_state::TurnStore;

/// `authoredByOther` of hooks/lib/kit-script-writes.mjs, which lives above this crate: `(tree, file, session)`.
pub type AuthoredByOther<'a> = &'a dyn Fn(&str, &str, &str) -> bool;

const STORE_DIR: &str = ".ai/";
const MS_PER_MIN: f64 = 60_000.0;

#[derive(Clone, Debug)]
pub struct Overlap {
    pub holder: Entry,
    pub files: Vec<String>,
}

/// Of `files`, those changed against HEAD or not tracked; all of them when git cannot say.
pub fn still_dirty(tree: &str, files: &[String], env: &Env) -> HashSet<String> {
    let mut out = HashSet::new();
    if files.is_empty() {
        return out;
    }
    let commands: [&[&str]; 2] = [&["diff", "--name-only", "-z", "--ignore-submodules=dirty", "HEAD", "--"], &["ls-files", "-z", "--others", "--exclude-standard", "--"]];
    for command in commands {
        let mut args = vec!["--literal-pathspecs"];
        args.extend_from_slice(command);
        args.extend(files.iter().map(String::as_str));
        let listed = git_try(&args, tree, env);
        if !listed.ok {
            return files.iter().cloned().collect();
        }
        out.extend(listed.out.split('\0').filter(|name| !name.is_empty()).map(str::to_string));
    }
    out
}

/// What a file was when git last found it uncommitted: tree, HEAD, path, size and time of its last change.
type DirtyAt = (String, String, String, u64, SystemTime);

static DIRTY: LazyLock<Mutex<HashSet<DirtyAt>>> = LazyLock::new(Mutex::default);

fn dirty_at(tree: &str, file: &str, env: &Env) -> Option<DirtyAt> {
    let head = common_git_dir(tree, env).map(|_| head_of(tree, env)).filter(|head| !head.is_empty())?;
    let found = std::fs::metadata(Path::new(tree).join(file)).ok()?;
    Some((tree.to_string(), head, file.to_string(), found.len(), found.modified().ok()?))
}

/// [`still_dirty`] of one file, asked of git once while neither the file nor HEAD changes. Only "uncommitted" is kept: a
/// kept answer can hold a claim, never let one go.
pub(crate) fn still_uncommitted(tree: &str, file: &str, env: &Env) -> bool {
    let kept = || DIRTY.lock().unwrap_or_else(PoisonError::into_inner);
    let at = dirty_at(tree, file, env);
    if at.as_ref().is_some_and(|at| kept().contains(at)) {
        return true;
    }
    let dirty = still_dirty(tree, &[file.to_string()], env).contains(file);
    if let Some(at) = at.filter(|_| dirty) {
        let mut held = kept();
        if held.len() >= VERDICTS_MAX {
            held.clear();
        }
        held.insert(at);
    }
    dirty
}

/// Verdicts held at most; the whole set is dropped when full.
const VERDICTS_MAX: usize = 4096;

/// What git has answered about a commit range and a file. Commit ids name fixed history, so an answer never goes stale.
static VERDICTS: LazyLock<Mutex<HashMap<[String; 4], bool>>> = LazyLock::new(Mutex::default);

/// Was the write made at `wrote_at_head` committed since; an empty head or a failing git keeps the hold. Git is asked
/// only when HEAD has moved past that commit, and once for each HEAD.
pub fn committed_since(tree: &str, file: &str, wrote_at_head: &str, env: &Env) -> bool {
    if wrote_at_head.is_empty() {
        return false;
    }
    // Empty where the folders cannot name the HEAD git would read.
    let head = common_git_dir(tree, env).map(|_| head_of(tree, env)).unwrap_or_default();
    if head == wrote_at_head {
        return false;
    }
    let key = (!head.is_empty()).then(|| [tree, wrote_at_head, &head, file].map(String::from));
    let verdicts = || VERDICTS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = key.as_ref().and_then(|key| verdicts().get(key).copied()) {
        return known;
    }
    let range = format!("{wrote_at_head}..HEAD");
    let found = git_try(&["--literal-pathspecs", "rev-list", "-1", &range, "--", file], tree, env);
    let committed = found.ok && !jstext::trim(&found.out).is_empty();
    if let Some(key) = key.filter(|_| found.ok) {
        let mut held = verdicts();
        if held.len() >= VERDICTS_MAX {
            held.clear();
        }
        held.insert(key, committed);
    }
    committed
}

pub struct OverlapQuery<'a> {
    pub holders: &'a Holders,
    pub turns: &'a TurnStore,
    pub tree: &'a str,
    pub session: &'a str,
    pub paths: &'a [String],
    pub now_ms: i64,
    pub env: &'a Env,
    pub authored_by_other: AuthoredByOther<'a>,
}

/// Every other live session whose uncommitted files touch the paths. An unreadable holder registry is an error.
pub fn overlapping_holders(query: &OverlapQuery) -> std::io::Result<Vec<Overlap>> {
    overlapping_holders_but(query, &|_| false)
}

/// [`overlapping_holders`] without the files `void` names, which git is never asked about.
pub(crate) fn overlapping_holders_but(query: &OverlapQuery, void: &dyn Fn(&str) -> bool) -> std::io::Result<Vec<Overlap>> {
    let OverlapQuery { holders, turns, tree, session, paths, now_ms, env, authored_by_other } = *query;
    let wanted: Vec<&str> = paths.iter().map(String::as_str).filter(|p| !p.is_empty() && *p != "*" && !p.starts_with(STORE_DIR)).collect();
    if wanted.is_empty() || holders.never_written() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for holder in holders.live_holders(tree, now_ms, true)? {
        let other = holder.get("session").and_then(Value::as_str).unwrap_or("").to_string();
        if other == session {
            continue;
        }
        let refused: HashSet<&str> = holder.get("refused").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        let mut candidates: Vec<String> = session_writes(turns, tree, &other)
            .into_iter()
            .filter(|f| !refused.contains(f.as_str()) && overlaps(&wanted, &[f.as_str()]) && !void(f))
            .collect();
        let wrote = session_write_heads(turns, tree, &other);
        let committed = |f: &str| committed_since(tree, f, wrote.get(f).map_or("", String::as_str), env);
        // One file costs one history question, fewer than the two that list what is dirty.
        if candidates.len() == 1 {
            candidates.retain(|f| !committed(f));
        }
        let dirty = still_dirty(tree, &candidates, env);
        let files: Vec<String> = candidates
            .into_iter()
            .filter(|f| dirty.contains(f) && !committed(f) && !authored_by_other(tree, f, &other))
            .collect();
        if !files.is_empty() {
            found.push(Overlap { holder, files });
        }
    }
    Ok(found)
}

/// `found` without the files of `named` that the asking session is credited with too, where the other session's credit is
/// in doubt: its call only ran while the file changed. A file the other session surely wrote and has not committed stays.
pub fn drop_doubted(query: &OverlapQuery, found: Vec<Overlap>, named: &[String]) -> Vec<Overlap> {
    if found.is_empty() || named.is_empty() {
        return found;
    }
    let OverlapQuery { turns, tree, session, env, .. } = *query;
    let mine: HashSet<String> = session_writes(turns, tree, session).into_iter().filter(|f| named.contains(f)).collect();
    let mut kept = Vec::new();
    for Overlap { holder, mut files } in found {
        let other = holder.get("session").and_then(Value::as_str).unwrap_or("");
        let sure = session_sure_heads(turns, tree, other);
        files.retain(|f| !mine.contains(f) || sure.get(f).is_some_and(|head| !committed_since(tree, f, head, env)));
        if !files.is_empty() {
            kept.push(Overlap { holder, files });
        }
    }
    kept
}

/// The lines a block message prints for those sessions.
pub fn overlap_lines(found: &[Overlap], now_ms: i64) -> Vec<String> {
    let mut lines = Vec::new();
    for Overlap { holder, files } in found {
        let text = |key: &str| holder.get(key).and_then(Value::as_str).unwrap_or("");
        let beat = holder.get("beatAt").and_then(Value::as_f64).unwrap_or(f64::NAN);
        let ago = jstext::number_text(((now_ms as f64 - beat) / MS_PER_MIN + 0.5).floor());
        let origin = if text("origin").is_empty() { String::new() } else { format!(" (from {})", text("origin")) };
        lines.push(format!("  \u{2022} session {}{origin}, last write {ago} min ago, has uncommitted changes to:", text("session")));
        lines.extend(files.iter().map(|f| format!("      {f}")));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use kit_base::exec::git;

    fn owned(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    fn repo(name: &str) -> (std::path::PathBuf, String) {
        let dir = std::env::temp_dir().join(format!("kit-overlap-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("fixture folder");
        let root = dir.to_string_lossy().into_owned();
        (dir, root)
    }

    #[test]
    fn a_holder_is_named_with_its_age_and_files() {
        let holder = serde_json::json!({ "session": "s2", "origin": "cli", "beatAt": 60_000 }).as_object().cloned().expect("object");
        let lines = overlap_lines(&[Overlap { holder, files: owned(&["a.rs"]) }], 150_000);
        assert_eq!(lines, ["  \u{2022} session s2 (from cli), last write 2 min ago, has uncommitted changes to:", "      a.rs"]);
    }

    #[test]
    fn a_failing_git_keeps_every_claim() {
        let (dir, root) = repo("none");
        let mut env = Env::from_process();
        env.set("GIT_DIR", &format!("{root}/no-such-dir"));
        assert_eq!(still_dirty(&root, &owned(&["a.rs"]), &env), owned(&["a.rs"]).into_iter().collect());
        assert!(!committed_since(&root, "a.rs", "abc123", &env));
        assert!(!committed_since(&root, "a.rs", "", &env));
        assert!(still_dirty(&root, &[], &env).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn names_are_read_literally_and_whole() {
        let (dir, root) = repo("names");
        let env = Env::from_process();
        let run = |args: &[&str]| {
            let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@t", "-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"];
            all.extend_from_slice(args);
            git(&all, &root, &env)
        };
        let write = |name: &str, body: &str| std::fs::write(dir.join(name), body).expect("fixture file");
        run(&["init", "-q"]);
        for name in ["a[1].rs", "a1.rs", "clean.rs"] {
            write(name, "one");
        }
        run(&["add", "-A"]);
        run(&["commit", "-qm", "one"]);
        let head = run(&["rev-parse", "HEAD"]).trim().to_string();
        write("a1.rs", "two");
        write(" sp ace.rs", "new");
        write("caf\u{e9}.rs", "new");
        let files = owned(&["a[1].rs", "clean.rs", " sp ace.rs", "caf\u{e9}.rs"]);
        assert_eq!(still_dirty(&root, &files, &env), owned(&[" sp ace.rs", "caf\u{e9}.rs"]).into_iter().collect());
        run(&["commit", "-qam", "two"]);
        assert!(committed_since(&root, "a1.rs", &head, &env));
        assert!(!committed_since(&root, "a[1].rs", &head, &env));
        let _ = std::fs::remove_dir_all(dir);
    }
}
