//! The commits a coordinator has still to name (hooks/lib/landed-since-reply.mjs): per repo, the project and each
//! checked-out submodule, those made this turn and those not pushed, less the ones a reply already named by sha. What git
//! answered is kept per repo with the refs it was asked about, so git is started again only when one of them moved.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::time::UNIX_EPOCH;

use hook_file_rules::git_refs::{files_answer, git_dirs, GitDirs};
use hook_reply_rules::landed_commits::{landed_this_turn, TURN_SKEW_MS};
use hook_reply_rules::open_bug_handover::UAT_LEADS;
use kit_base::jspath::{self, Style};
use kit_base::{exec, jstext, repo_fs, Env};
use serde_json::{json, Value};

pub const MAX_LISTED: usize = 8;
const SUBJECT_UNITS: usize = 80;
const SHORT_SHA: usize = 8;
const UNPUSHED_DEPTH: &str = "20";
const FIELD_SEP: char = '\x1f';

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    pub repo: String,
    pub sha: String,
    pub subject: String,
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn read(path: &str) -> String {
    fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
}

/// Every checked-out submodule, nested ones too, as `.gitmodules` names them.
pub fn submodules(root: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in read(&join(&[root, ".gitmodules"])).lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = jstext::trim(value).trim_matches('"');
        if !jstext::trim(key).eq_ignore_ascii_case("path") || value.is_empty() {
            continue;
        }
        let absolute = jspath::resolve(Style::native(), root, &[value]);
        if Path::new(&join(&[&absolute, ".git"])).exists() {
            let nested = submodules(&absolute);
            found.push(absolute);
            found.extend(nested);
        }
    }
    found
}

/// The values of the remote refs, a loose ref standing over its packed line.
fn remote_shas(dirs: &GitDirs) -> BTreeSet<String> {
    let mut loose = Vec::new();
    let mut folders = vec!["refs/remotes".to_string()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(join(&[&dirs.common, &folder])).into_iter().flatten().flatten() {
            let name = format!("{folder}/{}", entry.file_name().to_string_lossy());
            if entry.path().is_dir() {
                folders.push(name);
            } else {
                loose.push(name);
            }
        }
    }
    let mut shas: BTreeSet<String> = loose.iter().map(|name| jstext::trim(&read(&join(&[&dirs.common, name]))).to_string()).collect();
    for line in read(&join(&[&dirs.common, "packed-refs"])).lines() {
        if let Some((sha, name)) = line.split_once(' ') {
            if name.starts_with("refs/remotes/") && !loose.iter().any(|l| l == name) {
                shas.insert(sha.to_string());
            }
        }
    }
    shas
}

/// What the files say of a repo's HEAD and remotes.
struct Refs {
    /// The same while neither HEAD nor a remote ref has moved.
    key: String,
    /// No remote at all, or HEAD standing on a remote ref.
    nothing_unpushed: bool,
}

/// `None` when the files cannot answer, so git is asked every time.
fn refs(repo: &str, env: &Env) -> Option<Refs> {
    if !files_answer(env) {
        return None;
    }
    let dirs = git_dirs(repo).filter(|dirs| !dirs.refs_need_git())?;
    let head = repo_fs::head_commit(repo);
    if head.is_empty() {
        return None;
    }
    let shas = remote_shas(&dirs);
    let config = read(&join(&[&dirs.common, "config"]));
    let mut hasher = DefaultHasher::new();
    (&shas, &config).hash(&mut hasher);
    // An included config may name a remote this read cannot see.
    let no_remote = !config.is_empty() && !config.contains("[remote ") && !config.contains("[include");
    Some(Refs { key: format!("{head} {:x}", hasher.finish()), nothing_unpushed: no_remote || shas.contains(&head) })
}

/// `None` when git failed.
fn git(repo: &str, args: &[&str], env: &Env) -> Option<String> {
    let mut all = vec!["-C", repo];
    all.extend_from_slice(args);
    let ran = exec::git_try(&all, repo, env);
    ran.ok.then_some(ran.out)
}

fn landed(repo: &str, turn_start_ms: i64, env: &Env) -> Option<Vec<(String, String)>> {
    let commits: Vec<_> = landed_this_turn(repo, turn_start_ms, env).into_iter().map(|c| (c.sha, c.subject)).collect();
    // A failed git reads there as no commit, so none counts only when git answers right after.
    (!commits.is_empty() || git(repo, &["log", "-n", "1", "--pretty=%H"], env).is_some()).then_some(commits)
}

fn unpushed(repo: &str, env: &Env) -> Option<Vec<(String, String)>> {
    if jstext::trim(&git(repo, &["remote"], env)?).is_empty() {
        return Some(Vec::new());
    }
    let format = format!("--pretty=%H{FIELD_SEP}%s");
    let log = git(repo, &["log", &format, "-n", UNPUSHED_DEPTH, "HEAD", "--not", "--remotes"], env)?;
    let line = |line: &str| {
        let (sha, subject) = line.split_once(FIELD_SEP).unwrap_or((line, ""));
        (sha.to_string(), subject.to_string())
    };
    Some(log.split('\n').filter(|l| !l.is_empty()).map(line).collect())
}

/// The answer `memo` holds for this repo's `kind` under `key`, else what `ask` gives, kept there. Nothing is kept
/// without a key or when git failed, so it is asked again.
fn recalled(memo: &mut Value, repo: &str, kind: &str, key: Option<String>, ask: impl FnOnce() -> Option<Vec<(String, String)>>) -> Vec<(String, String)> {
    let Some(key) = key else { return ask().unwrap_or_default() };
    let held = &memo[repo][kind];
    if held["key"] == key.as_str() {
        if let Ok(commits) = serde_json::from_value(held["commits"].clone()) {
            return commits;
        }
    }
    let Some(commits) = ask() else { return Vec::new() };
    memo[repo][kind] = json!({ "key": key, "commits": commits });
    commits
}

/// False when HEAD's reflog was last written before the turn began, so no commit of this clone is that new.
fn moved_since(repo: &str, since_ms: i64) -> bool {
    let log = git_dirs(repo).map(|dirs| join(&[&dirs.own, "logs", "HEAD"]));
    let written = log.and_then(|log| fs::metadata(log).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok());
    written.is_none_or(|at| at.as_millis() as i64 >= since_ms - TURN_SKEW_MS)
}

/// Newest first per repo. `turn_start_ms` 0 counts the unpushed commits alone. `named` gives the shas earlier replies
/// named, and is asked only when there is a commit to judge. `memo` holds git's earlier answers and takes the new ones.
pub fn pending(root: &str, turn_start_ms: i64, env: &Env, memo: &mut Value, named: &dyn Fn(Vec<String>) -> Vec<String>) -> Vec<Pending> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for repo in std::iter::once(root.to_string()).chain(submodules(root)) {
        let mut commits: Vec<(String, String)> = Vec::new();
        let at = refs(&repo, env);
        if turn_start_ms != 0 && moved_since(&repo, turn_start_ms) {
            let key = at.as_ref().map(|refs| format!("{} {turn_start_ms}", refs.key));
            commits.extend(recalled(memo, &repo, "turn", key, || landed(&repo, turn_start_ms, env)));
        }
        if !at.as_ref().is_some_and(|refs| refs.nothing_unpushed) {
            commits.extend(recalled(memo, &repo, "unpushed", at.map(|refs| refs.key), || unpushed(&repo, env)));
        }
        commits.retain(|(sha, _)| !sha.is_empty() && seen.insert(sha.clone()));
        if commits.is_empty() {
            continue;
        }
        let open = named(commits.iter().map(|(sha, _)| sha.clone()).collect());
        let name = jspath::basename(Style::native(), &repo).to_string();
        for (sha, subject) in commits.into_iter().filter(|(sha, _)| open.contains(sha)) {
            let units: Vec<u16> = subject.encode_utf16().take(SUBJECT_UNITS).collect();
            out.push(Pending { repo: name.clone(), sha, subject: String::from_utf16_lossy(&units) });
        }
    }
    out
}

/// The notice for the commits not listed before; `None` when there is none.
pub fn notice(pending: &[Pending], listed: &[&str]) -> Option<String> {
    let fresh: Vec<&Pending> = pending.iter().filter(|c| !listed.contains(&c.sha.as_str())).collect();
    if fresh.is_empty() {
        return None;
    }
    let leads = UAT_LEADS.iter().map(|lead| format!("\"{lead}:\"")).collect::<Vec<_>>().join(", ");
    let mut lines = vec![format!(
        "LANDED SINCE LAST REPLY: name each sha in your reply (the Stop landing alert asks for them; 7 hex characters suffice) and give a line led by {leads} with the step after it, or [no-test: <reason>]:"
    )];
    lines.extend(fresh.iter().take(MAX_LISTED).map(|c| format!("  {} {} {}", c.repo, c.sha.get(..SHORT_SHA).unwrap_or(&c.sha), c.subject)));
    if fresh.len() > MAX_LISTED {
        lines.push(format!("  +{} more (t receipt lists them)", fresh.len() - MAX_LISTED));
    }
    Some(lines.join("\n"))
}
