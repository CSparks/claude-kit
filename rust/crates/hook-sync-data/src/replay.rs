//! Local commits replayed onto the fetched tip with `git merge-tree`. The tree and index stay untouched until the replay
//! ended and `kept` found every side's work in it; then `moving` moves the branch and refuses on an overlap with an
//! uncommitted edit. A conflict in an append-only `*.jsonl` is the union of both sides' lines; any other stops with file
//! names. The state before stays under `refs/kit-sync/before/<commit>`.

use std::collections::HashSet;
use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};

use kit_base::private_dir::private_dir;
use kit_base::Env;

use crate::git::{as_sha, failed, Failure, Repo};
use crate::kept::{self, Histories};
use crate::moving::move_branch;

const MAX_REPLAYS: usize = 3;
const SHORT_SHA: usize = 8;
const MERGE_TREE_CONFLICT: i32 = 1;
const BEFORE: &str = "refs/kit-sync/before/";
const LEFT_OUT: &str = "refs/kit-sync/left-out/";
/// So many states before a replay stay named, the newest.
const STATES_KEPT: usize = 50;

type Side = Option<(String, String)>;

/// Each conflicted path with our and their `(mode, oid)`, from lines of `<mode> <oid> <stage>\t<path>`: stage 2 is ours
/// and 3 theirs. `None` when a line reads otherwise.
fn conflicts(listed: &str) -> Option<Vec<(String, Side, Side)>> {
    let mut paths: Vec<(String, Side, Side)> = Vec::new();
    for line in listed.lines().filter(|line| !line.is_empty()) {
        let (entry, path) = line.split_once('\t')?;
        let mut parts = entry.split(' ');
        let (mode, oid, stage) = (parts.next()?, parts.next()?, parts.next()?);
        let at = paths.iter().position(|(p, ..)| p == path).unwrap_or_else(|| {
            paths.push((path.to_string(), None, None));
            paths.len() - 1
        });
        let side = Some((mode.to_string(), oid.to_string()));
        match stage {
            "1" => {}
            "2" => paths[at].1 = side,
            "3" => paths[at].2 = side,
            _ => return None,
        }
    }
    Some(paths)
}

/// The merged tree with both sides' lines of each conflicted append-only file written into it.
fn resolve(repo: &Repo, tree: &str, listed: &str) -> Result<String, Failure> {
    let paths = conflicts(listed).filter(|paths| !paths.is_empty()).ok_or_else(|| failed("git", format!("git merge-tree listed no conflict: {listed:?}")))?;
    let stuck: Vec<String> = paths.iter().filter(|(p, ours, theirs)| !p.ends_with(".jsonl") || ours.is_none() || theirs.is_none()).map(|(p, ..)| p.clone()).collect();
    if !stuck.is_empty() {
        return Err(Failure { kind: "conflict", files: stuck, error: String::new() });
    }
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let own = private_dir("claude-kit-sync", repo.env);
    if own.is_empty() {
        return Err(failed("git", "no folder of this user alone can hold the index of a merge"));
    }
    let index = format!("{own}/index-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let clear = || [index.clone(), format!("{index}.lock")].map(fs::remove_file);
    let _ = clear();
    let written = write_union(repo, tree, &paths, &index);
    let _ = clear();
    written
}

fn write_union(repo: &Repo, tree: &str, paths: &[(String, Side, Side)], index: &str) -> Result<String, Failure> {
    let mut env = repo.env.clone();
    env.set("GIT_INDEX_FILE", index);
    repo.need_with(&["read-tree", tree], &env, None)?;
    for (path, ours, theirs) in paths {
        let (Some((mode, ours)), Some((_, theirs))) = (ours, theirs) else { continue };
        let blob = |oid: &str| {
            let done = repo.need_with(&["cat-file", "blob", oid], repo.env, None)?;
            String::from_utf8(done.out).map_err(|_| Failure { kind: "conflict", files: vec![path.clone()], error: String::new() })
        };
        let merged = union_lines(&blob(ours)?, &blob(theirs)?);
        let oid = as_sha(&repo.need_with(&["hash-object", "-w", "--stdin"], repo.env, Some(merged.as_bytes()))?.text())?;
        repo.need_with(&["update-index", "--add", "--cacheinfo", &format!("{mode},{oid},{path}")], &env, None)?;
    }
    as_sha(&repo.need_with(&["write-tree"], &env, None)?.text())
}

/// The commit that stands for `base..head` on top of `tip`.
fn replay(repo: &Repo, base: &str, tip: &str, head: &str) -> Result<String, Failure> {
    let local = format!("{base}..{head}");
    if repo.count(&["--merges", &local])? != 0 {
        return Err(failed("merge-commit", "the local history holds a merge commit; replaying it needs a person"));
    }
    let log = repo.need(&["log", "--reverse", "--format=%H%x00%an%x00%ae%x00%aI%x00%B%x01", &local])?;
    let records: Vec<&str> = log.split('\u{1}').map(|r| r.strip_prefix('\n').unwrap_or(r)).filter(|r| !r.is_empty()).collect();
    if repo.count(&[&local])? != records.len() as u64 {
        return Err(failed("git", "git log did not list every local commit"));
    }
    let mut tip = tip.to_string();
    for record in records {
        let mut fields = record.splitn(5, '\0');
        let [Some(sha), Some(name), Some(email), Some(date), Some(message)] = std::array::from_fn(|_| fields.next()) else {
            return Err(failed("git", "git log gave a commit in another form"));
        };
        tip = replay_one(repo, &tip, sha, &author(repo.env, name, email, date), message)?;
    }
    Ok(tip)
}

fn author(env: &Env, name: &str, email: &str, date: &str) -> Env {
    let mut env = env.clone();
    for (key, value) in [("GIT_AUTHOR_NAME", name), ("GIT_AUTHOR_EMAIL", email), ("GIT_AUTHOR_DATE", date)] {
        env.set(key, value);
    }
    env
}

fn replay_one(repo: &Repo, tip: &str, sha: &str, author: &Env, message: &str) -> Result<String, Failure> {
    let merged = repo.run(&["merge-tree", "--write-tree", "--no-messages", &format!("--merge-base={sha}^"), tip, sha]);
    let out = merged.text();
    let (first, listed) = out.split_once('\n').unwrap_or((&out, ""));
    let tree = match merged.code {
        0 => as_sha(first)?,
        MERGE_TREE_CONFLICT => resolve(repo, &as_sha(first)?, listed).map_err(|failure| match failure.kind {
            "conflict" => {
                let short: String = sha.chars().take(SHORT_SHA).collect();
                let subject = message.split('\n').next().unwrap_or("");
                Failure { error: format!("commit {short} ({subject}) conflicts with the remote"), ..failure }
            }
            _ => failure,
        })?,
        _ => return Err(failed("unsupported", format!("git merge-tree failed: {}", merged.err))),
    };
    // The remote already has the change.
    if tree == repo.sha(&["rev-parse", &format!("{tip}^{{tree}}")])? {
        return Ok(tip.to_string());
    }
    as_sha(&repo.need_with(&["commit-tree", &tree, "-p", tip, "-F", "-"], author, Some(message.as_bytes()))?.text())
}

/// Moves the branch to its commits on top of `tip` and gives where it is. A commit another session lands meanwhile would be
/// dropped by the move, so the replay runs again from the new head.
pub fn rebase_onto(repo: &Repo, tip: &str) -> Result<String, Failure> {
    for _ in 0..MAX_REPLAYS {
        let head = repo.head()?;
        repo.need(&["update-ref", &format!("{BEFORE}{head}"), &head])?;
        let base = repo.sha(&["merge-base", &head, tip])?;
        let result = replay(repo, &base, tip, &head)?;
        kept::check(repo, &Histories { base: &base, local: &head, remote: tip, result: &result })?;
        if repo.head()? != head {
            continue;
        }
        move_branch(repo, &head, &result)?;
        // What the move left behind is what was replayed, or it goes back.
        let left = repo.sha(&["rev-parse", "ORIG_HEAD"]);
        if left.as_ref().is_ok_and(|left| *left == head) {
            return Ok(result);
        }
        let back = match repo.head()? == result {
            true => move_branch(repo, &result, left.as_deref().unwrap_or(&head)),
            false => Err(failed("left-out", "another commit is on top of the move")),
        };
        let left = left?;
        if let Err(why) = back {
            return Err(left_out(repo, &left, &why.error));
        }
    }
    Err(failed("blocked", "the local branch kept moving during the replay (another session is committing)"))
}

/// Names the commit another session made just before the move, when the branch cannot go back to it.
fn left_out(repo: &Repo, commit: &str, why: &str) -> Failure {
    let kept = match repo.need(&["update-ref", &format!("{LEFT_OUT}{commit}"), commit]) {
        Ok(_) => format!("{LEFT_OUT}{commit} keeps it until then"),
        Err(failure) => format!("it could not be named: {}", failure.error),
    };
    failed("left-out", format!("commit {commit} of another session is no longer on the branch ({why}); `git cherry-pick {commit}` in the data repo puts it back, and {kept}"))
}

/// Unnames the oldest states before a replay. Best effort: one that stays named costs nothing.
pub fn forget_old_states(repo: &Repo) {
    let named = repo.run(&["for-each-ref", "--sort=-committerdate", "--format=%(refname)", BEFORE]);
    for old in named.text().lines().skip(STATES_KEPT).filter(|_| named.code == 0) {
        repo.run(&["update-ref", "-d", old]);
    }
}

fn union_lines(ours: &str, theirs: &str) -> String {
    let mut result: Vec<&str> = ours.split('\n').collect();
    if result.last() == Some(&"") {
        result.pop();
    }
    let mut seen: HashSet<&str> = result.iter().copied().collect();
    result.extend(theirs.split('\n').filter(|line| !line.is_empty() && seen.insert(line)));
    format!("{}\n", result.join("\n"))
}
