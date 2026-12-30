//! Working-tree and remote state of a repo, and its rendering (hooks/lib/git-state.mjs). An offline or remote-less
//! repo degrades to None or empty.

use std::fs::{self, File, FileTimes};
use std::time::{Duration, UNIX_EPOCH};

use kit_base::jspath::{self, Style};
use kit_base::repo_git::{self, Outside};
use kit_base::runner::Ending;
use kit_base::{jstext, stat_cache, Env};

use crate::js::pattern;

const FETCH_LIMIT_MS: u64 = 30_000;
const FETCH_MIN_AGE_MS: f64 = 5.0 * 60.0 * 1000.0;
/// The pause after a failed fetch, so an offline machine does not fetch at every event.
const FETCH_RETRY_MS: f64 = 2.0 * 60.0 * 1000.0;
pub const WIP_FILES: usize = 12;
pub const WIP_COMMITS: usize = 10;
const UNPUSHED_LINE_MAX: usize = 140;

const CALL_LIMIT_MS: u64 = 30_000;

/// It asks nobody for anything and takes no index lock.
const QUIET: [(&str, &str); 3] = [("GIT_TERMINAL_PROMPT", "0"), ("GIT_OPTIONAL_LOCKS", "0"), ("GCM_INTERACTIVE", "never")];

/// The trimmed output, or why there is none.
fn answer(repo: &str, args: &[&str], env: &Env) -> Result<String, String> {
    let ran = repo_git::run(repo, args, None, Some(CALL_LIMIT_MS), env, &QUIET).map_err(|why| match why {
        Outside::NoRepo => "no repository holds it, so git was not started".to_string(),
        Outside::Refused => "its repository is broken or leads to another machine, so git was not started".to_string(),
    })?;
    let text = |bytes: &[u8]| jstext::trim(&String::from_utf8_lossy(bytes)).to_string();
    match ran.ending {
        _ if ran.succeeded() => Ok(text(&ran.stdout)),
        Ending::NotStarted(why) => Err(format!("git was not started ({why})")),
        Ending::TimedOut => Err("git passed its time limit".to_string()),
        Ending::Exited(_) => Err(format!("git failed ({})", text(&ran.stderr).lines().next().unwrap_or("without a word"))),
    }
}

/// The trimmed output, or empty when git failed, was not started or passed its time limit.
pub(crate) fn git(repo: &str, args: &[&str], env: &Env) -> String {
    answer(repo, args, env).unwrap_or_default()
}

fn lines(text: &str) -> Vec<String> {
    if text.is_empty() {
        Vec::new()
    } else {
        text.split('\n').map(str::to_string).collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wip {
    pub clean: bool,
    pub dirty: Vec<String>,
    pub unpushed: Vec<String>,
    /// Why git did not tell; the lists are then empty and `clean` is false.
    pub unread: Option<String>,
}

/// Uncommitted and unpushed, as raw lines. The whole output is trimmed, so the first line of an unstaged change loses
/// its leading space, as in the JavaScript.
pub fn wip_summary(repo: &str, env: &Env) -> Wip {
    let read = || -> Result<Wip, String> {
        let dirty = answer(repo, &["status", "--porcelain"], env)?;
        let unpushed = answer(repo, &["log", "--branches", "--not", "--remotes", "--oneline"], env)?;
        Ok(Wip { clean: dirty.is_empty() && unpushed.is_empty(), dirty: lines(&dirty), unpushed: lines(&unpushed), unread: None })
    };
    read().unwrap_or_else(|why| Wip { unread: Some(why), ..Wip::default() })
}

/// The HTTPS web base of a remote URL in its common forms.
pub fn web_url(remote: &str) -> Option<String> {
    // One class for each part of an address: nothing that ends an authority belongs in a user or host, and an address
    // with a query or a fragment is no repository.
    const USER: &str = r"(?:[^@/?#\\\s]+@)?";
    const HOST: &str = r"([^@:/?#\\\s]+(?::[0-9]+)?)";
    const PATH: &str = r"([^?#\s]+?)(?:\.git)?$";
    let forms = [
        pattern!(&format!(r"^git@{HOST}:{PATH}")),
        pattern!(&format!(r"^ssh://{USER}{HOST}/{PATH}")),
        pattern!(&format!(r"^https?://{USER}{HOST}/{PATH}")),
    ];
    forms.iter().find_map(|re| re.captures(remote).map(|m| format!("https://{}/{}", &m[1], &m[2])))
}

pub fn remote_web_url(root: &str, env: &Env) -> Option<String> {
    web_url(&git(root, &["remote", "get-url", "origin"], env))
}

/// The stamp of the last fetch that succeeded ("fetched") or failed ("fetch-failed").
fn fetch_stamp(kind: &str, repo: &str, env: &Env, kit_root: &str) -> String {
    let name = format!("{kind}-{}", stat_cache::path_key(repo));
    jspath::join(Style::native(), &[&stat_cache::cache_dir(env, kit_root), &name])
}

const FETCHED: &str = "fetched";
const FAILED: &str = "fetch-failed";

fn stamped_within(stamp: &str, now_ms: i64, age_ms: f64) -> bool {
    fs::metadata(stamp).is_ok_and(|m| now_ms as f64 - stat_cache::mtime_ms(&m) < age_ms)
}

pub fn fetch_due(repo: &str, now_ms: i64, env: &Env, kit_root: &str) -> bool {
    !stamped_within(&fetch_stamp(FETCHED, repo, env, kit_root), now_ms, FETCH_MIN_AGE_MS)
        && !stamped_within(&fetch_stamp(FAILED, repo, env, kit_root), now_ms, FETCH_RETRY_MS)
}

/// True while the latest fetch of the repo is a failed one.
pub fn fetch_failed(repo: &str, env: &Env, kit_root: &str) -> bool {
    std::path::Path::new(&fetch_stamp(FAILED, repo, env, kit_root)).exists()
}

/// The stamps only throttle and tell; losing one costs one more fetch.
fn stamp_fetch(repo: &str, succeeded: bool, now_ms: i64, env: &Env, kit_root: &str) {
    if succeeded {
        let _ = fs::remove_file(fetch_stamp(FAILED, repo, env, kit_root));
    }
    let stamp = fetch_stamp(if succeeded { FETCHED } else { FAILED }, repo, env, kit_root);
    let touch = || -> std::io::Result<()> {
        if !std::path::Path::new(&stamp).exists() {
            fs::create_dir_all(stat_cache::cache_dir(env, kit_root))?;
            fs::write(&stamp, "")?;
        }
        let at = UNIX_EPOCH + Duration::from_millis(u64::try_from(now_ms).unwrap_or(0));
        File::options().write(true).open(&stamp)?.set_times(FileTimes::new().set_accessed(at).set_modified(at))
    };
    let _ = touch();
}

/// `git fetch --quiet`, ended at its time limit. False when it did not bring the repository up to date; a folder that
/// is no repository has nothing to fetch.
fn fetch(repo: &str, env: &Env, limit_ms: u64) -> bool {
    repo_git::run(repo, &["fetch", "--quiet"], None, Some(limit_ms), env, &QUIET).map_or_else(|why| why == Outside::NoRepo, |ran| ran.succeeded())
}

/// Fetches every due repo at once and returns when all have ended. Each may take `left_ms`, 30 s at most, so only a run
/// nothing waits for calls this.
pub fn fetch_repos(repos: &[String], now_ms: i64, left_ms: u64, env: &Env, kit_root: &str) {
    let due: Vec<&String> = repos.iter().filter(|r| fetch_due(r, now_ms, env, kit_root)).collect();
    let limit_ms = left_ms.min(FETCH_LIMIT_MS);
    std::thread::scope(|scope| {
        for repo in due {
            scope.spawn(move || {
                let succeeded = fetch(repo, env, limit_ms);
                stamp_fetch(repo, succeeded, now_ms, env, kit_root);
            });
        }
    });
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AheadBehind {
    pub ahead: u64,
    pub behind: u64,
    pub diverged: bool,
}

/// Against the upstream as last fetched; None with no upstream or a detached head.
pub fn ahead_behind(repo: &str, env: &Env) -> Option<AheadBehind> {
    let out = git(repo, &["rev-list", "--left-right", "--count", "HEAD...@{upstream}"], env);
    let counts = pattern!(r"^(\d+)\s+(\d+)$").captures(&out)?;
    let (ahead, behind) = (counts[1].parse().ok()?, counts[2].parse().ok()?);
    Some(AheadBehind { ahead, behind, diverged: ahead > 0 && behind > 0 })
}

/// A long line cut to the limit, counted in UTF-16 units as the JavaScript slices it.
fn cut(line: &str) -> String {
    let units: Vec<u16> = line.encode_utf16().collect();
    if units.len() <= UNPUSHED_LINE_MAX {
        return line.to_string();
    }
    format!("{}…", String::from_utf16_lossy(&units[..UNPUSHED_LINE_MAX - 1]))
}

/// The working-tree readout of one repo, shared by orient and survey.
pub fn format_wip(label: &str, files: usize, commits: usize, wip: &Wip) -> String {
    if let Some(why) = &wip.unread {
        return format!("{label}: not checked, {why}");
    }
    if wip.clean {
        return format!("{label}: clean + pushed");
    }
    let mut out = vec![format!("{label}:")];
    if !wip.dirty.is_empty() {
        out.push(format!("  {} uncommitted —", wip.dirty.len()));
        out.extend(wip.dirty.iter().take(files).map(|l| format!("    {l}")));
        if wip.dirty.len() > files {
            out.push(format!("    …+{} more", wip.dirty.len() - files));
        }
    }
    if !wip.unpushed.is_empty() {
        out.push(format!("  {} unpushed (local-only) commit(s) —", wip.unpushed.len()));
        out.extend(wip.unpushed.iter().take(commits).map(|l| format!("    {}", cut(l))));
    }
    out.join("\n")
}
