//! Levels the data repo with its remote and pushes (hooks/lib/data-sync.mjs): two machines write one repo. Local
//! commits are replayed onto the fetched tip with `git merge-tree`; the tree and index stay untouched until the replay
//! ends, then `git reset --keep` moves the branch and refuses on an overlap with an uncommitted edit. A conflict in an
//! append-only `*.jsonl` is the union of both sides' lines; any other conflict stops with file names.

use std::collections::HashSet;
use std::fs;

use kit_base::runner::{run_program, Program, Ran};
use kit_base::Env;

const MAX_PUSH_ATTEMPTS: usize = 3;
const MAX_REPLAYS: usize = 3;
const SHORT_SHA: usize = 8;
const LIMIT_MS: u64 = 60_000;
const MERGE_TREE_CONFLICT: i32 = 1;

pub struct Repo<'a> {
    pub root: &'a str,
    pub env: &'a Env,
}

#[derive(Debug)]
pub struct Failure {
    /// fetch, conflict, blocked, push, merge-commit or unsupported.
    pub kind: &'static str,
    pub files: Vec<String>,
    pub error: String,
}

fn failed(kind: &'static str, error: impl Into<String>) -> Failure {
    Failure { kind, files: Vec::new(), error: error.into() }
}

struct Done {
    code: i32,
    out: String,
    err: String,
}

impl Repo<'_> {
    fn call(&self, args: &[&str], env: &Env, stdin: Option<&[u8]>) -> Done {
        let Ran { ending, stdout, stderr } = run_program(&Program { program: "git", args, cwd: self.root, env, stdin, limit_ms: Some(LIMIT_MS) });
        let code = match ending {
            kit_base::runner::Ending::Exited(Some(code)) => code,
            _ => -1,
        };
        let err = String::from_utf8_lossy(&stderr).trim().to_string();
        let err = if code == -1 && err.is_empty() { format!("git {} did not finish: {ending:?}", args.join(" ")) } else { err };
        Done { code, out: String::from_utf8_lossy(&stdout).into_owned(), err }
    }

    fn run(&self, args: &[&str]) -> Done {
        self.call(args, self.env, None)
    }

    fn line(&self, args: &[&str]) -> String {
        self.run(args).out.trim().to_string()
    }

    fn upstream(&self) -> String {
        let named = self.run(&["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]);
        if named.code == 0 && !named.out.trim().is_empty() {
            return named.out.trim().to_string();
        }
        format!("origin/{}", self.line(&["rev-parse", "--abbrev-ref", "HEAD"]))
    }

    pub fn ahead_count(&self) -> u64 {
        let counted = self.run(&["rev-list", "--count", &format!("{}..HEAD", self.upstream())]);
        if counted.code == 0 { counted.out.trim().parse().unwrap_or(0) } else { 0 }
    }

    /// Both sides' lines of each conflicted append-only file, written into the merged tree; the stuck files otherwise.
    fn resolve(&self, tree: &str, listed: &[&str]) -> Result<String, Vec<String>> {
        // `<mode> <oid> <stage>\t<path>`, stage 2 ours and 3 theirs.
        type Side = Option<(String, String)>;
        let mut paths: Vec<(String, Side, Side)> = Vec::new();
        for line in listed {
            let Some((entry, path)) = line.split_once('\t') else { continue };
            let mut parts = entry.split(' ');
            let (Some(mode), Some(oid), Some(stage @ ("1" | "2" | "3"))) = (parts.next(), parts.next(), parts.next()) else { continue };
            if !paths.iter().any(|(p, ..)| p == path) {
                paths.push((path.to_string(), None, None));
            }
            let Some(found) = paths.iter_mut().find(|(p, ..)| p == path) else { continue };
            let side = Some((mode.to_string(), oid.to_string()));
            match stage {
                "2" => found.1 = side,
                "3" => found.2 = side,
                _ => {}
            }
        }
        let stuck: Vec<String> = paths.iter().filter(|(p, ours, theirs)| !p.ends_with(".jsonl") || ours.is_none() || theirs.is_none()).map(|(p, ..)| p.clone()).collect();
        if !stuck.is_empty() {
            return Err(stuck);
        }
        let all: Vec<String> = paths.iter().map(|(p, ..)| p.clone()).collect();
        let index = format!("{}/kit-sync-index-{}", std::env::temp_dir().to_string_lossy(), std::process::id());
        let mut env = self.env.clone();
        env.set("GIT_INDEX_FILE", &index);
        self.call(&["read-tree", tree], &env, None);
        for (path, ours, theirs) in &paths {
            let (Some((mode, ours)), Some((_, theirs))) = (ours, theirs) else { continue };
            let blob = |oid: &str| self.run(&["cat-file", "blob", oid]).out;
            let merged = union_lines(&blob(ours), &blob(theirs));
            let oid = self.call(&["hash-object", "-w", "--stdin"], self.env, Some(merged.as_bytes())).out.trim().to_string();
            self.call(&["update-index", "--add", "--cacheinfo", &format!("{mode},{oid},{path}")], &env, None);
        }
        let written = self.call(&["write-tree"], &env, None);
        let _ = fs::remove_file(&index);
        if written.code == 0 { Ok(written.out.trim().to_string()) } else { Err(all) }
    }

    fn replay(&self, upstream: &str, head: &str) -> Result<String, Failure> {
        if self.line(&["rev-list", "--merges", "--count", &format!("{upstream}..{head}")]) != "0" {
            return Err(failed("merge-commit", "the local history holds a merge commit; replaying it needs a person"));
        }
        let base = self.line(&["merge-base", head, upstream]);
        let mut tip = self.line(&["rev-parse", upstream]);
        let log = self.run(&["log", "--reverse", "--format=%H%x00%an%x00%ae%x00%aI%x00%B%x01", &format!("{base}..{head}")]).out;
        for record in log.split('\u{1}').map(|r| r.strip_prefix('\n').unwrap_or(r)).filter(|r| !r.is_empty()) {
            let mut fields = record.splitn(5, '\0');
            let [Some(sha), Some(name), Some(email), Some(date), Some(message)] = std::array::from_fn(|_| fields.next()) else { continue };
            let merged = self.run(&["merge-tree", "--write-tree", "--no-messages", &format!("--merge-base={sha}^"), &tip, sha]);
            let mut lines = merged.out.split('\n');
            let mut tree = lines.next().unwrap_or("").trim().to_string();
            if merged.code == MERGE_TREE_CONFLICT {
                tree = self.resolve(&tree, &lines.collect::<Vec<_>>()).map_err(|files| {
                    let subject = message.split('\n').next().unwrap_or("");
                    let short: String = sha.chars().take(SHORT_SHA).collect();
                    Failure { kind: "conflict", files, error: format!("commit {short} ({subject}) conflicts with the remote") }
                })?;
            } else if merged.code != 0 {
                return Err(failed("unsupported", format!("git merge-tree failed: {}", merged.err)));
            }
            if tree == self.line(&["rev-parse", &format!("{tip}^{{tree}}")]) {
                continue;
            }
            let mut env = self.env.clone();
            env.set("GIT_AUTHOR_NAME", name);
            env.set("GIT_AUTHOR_EMAIL", email);
            env.set("GIT_AUTHOR_DATE", date);
            let made = self.call(&["commit-tree", &tree, "-p", &tip, "-F", "-"], &env, Some(message.as_bytes()));
            if made.code != 0 {
                return Err(failed("unsupported", format!("git commit-tree failed: {}", made.err)));
            }
            tip = made.out.trim().to_string();
        }
        Ok(tip)
    }

    /// A commit another session lands during the replay would be dropped by the reset, so the replay runs again from
    /// the new head.
    fn rebase_onto(&self, upstream: &str) -> Result<(), Failure> {
        for _ in 0..MAX_REPLAYS {
            let head = self.line(&["rev-parse", "HEAD"]);
            let tip = self.replay(upstream, &head)?;
            if self.line(&["rev-parse", "HEAD"]) != head {
                continue;
            }
            let moved = self.run(&["reset", "--keep", &tip]);
            if moved.code != 0 {
                return Err(failed("blocked", format!("an incoming file overlaps an uncommitted edit: {}", moved.err)));
            }
            return Ok(());
        }
        Err(failed("blocked", "the local branch kept moving during the replay (another session is committing)"))
    }

    /// True when the remote's commits were taken in first.
    pub fn sync_push(&self) -> Result<bool, Failure> {
        let mut rebased = false;
        let mut refusal = String::from("push did not complete");
        for _ in 0..MAX_PUSH_ATTEMPTS {
            let upstream = self.upstream();
            let (remote, branch) = upstream.split_once('/').unwrap_or((&upstream, ""));
            let fetched = self.run(&["fetch", remote]);
            if fetched.code != 0 {
                return Err(failed("fetch", fetched.err));
            }
            if self.line(&["rev-list", "--count", &format!("HEAD..{upstream}")]).parse::<u64>().unwrap_or(0) > 0 {
                self.rebase_onto(&upstream)?;
                rebased = true;
            }
            let pushed = self.run(&["push", remote, &format!("HEAD:{branch}")]);
            if pushed.code == 0 {
                return Ok(rebased);
            }
            refusal = pushed.err;
        }
        Err(failed("push", refusal))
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
