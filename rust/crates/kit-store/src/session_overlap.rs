//! The per-file test of two sessions writing one checkout (hooks/lib/session-overlap.mjs). A git or registry read that
//! fails keeps a claim; it never reads as "nothing changed".

use std::collections::HashSet;
use std::path::Path;

use kit_base::exec::git_try;
use kit_base::{jstext, Env};
use serde_json::Value;

use crate::checkout_holder::{Entry, Holders};
use crate::frameworks::path_overlap::overlaps;
use crate::frameworks::turn_writes::{session_write_heads, session_writes};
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

/// Was the write made at `wrote_at_head` committed since; an empty head or a failing git keeps the hold.
pub fn committed_since(tree: &str, file: &str, wrote_at_head: &str, env: &Env) -> bool {
    if wrote_at_head.is_empty() {
        return false;
    }
    let range = format!("{wrote_at_head}..HEAD");
    let found = git_try(&["--literal-pathspecs", "rev-list", "-1", &range, "--", file], tree, env);
    found.ok && !jstext::trim(&found.out).is_empty()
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
    let OverlapQuery { holders, turns, tree, session, paths, now_ms, env, authored_by_other } = *query;
    let wanted: Vec<&str> = paths.iter().map(String::as_str).filter(|p| !p.is_empty() && *p != "*" && !p.starts_with(STORE_DIR)).collect();
    // No registry yet holds no holder.
    if wanted.is_empty() || matches!(Path::new(&holders.dir).try_exists(), Ok(false)) {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for holder in holders.live_holders(tree, now_ms, true)? {
        let other = holder.get("session").and_then(Value::as_str).unwrap_or("").to_string();
        if other == session {
            continue;
        }
        let refused: HashSet<&str> = holder.get("refused").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        let candidates: Vec<String> = session_writes(turns, tree, &other)
            .into_iter()
            .filter(|f| !refused.contains(f.as_str()) && overlaps(&wanted, &[f.as_str()]))
            .collect();
        let dirty = still_dirty(tree, &candidates, env);
        let wrote = session_write_heads(turns, tree, &other);
        let files: Vec<String> = candidates
            .into_iter()
            .filter(|f| {
                let head = wrote.get(f).map_or("", String::as_str);
                dirty.contains(f) && !committed_since(tree, f, head, env) && !authored_by_other(tree, f, &other)
            })
            .collect();
        if !files.is_empty() {
            found.push(Overlap { holder, files });
        }
    }
    Ok(found)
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
