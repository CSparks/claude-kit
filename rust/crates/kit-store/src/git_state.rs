//! Working-tree and remote state of a repo, and its rendering (hooks/lib/git-state.mjs). An offline or remote-less
//! repo degrades to None or empty.

use std::fs::{self, File, FileTimes};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, UNIX_EPOCH};

use kit_base::jspath::{self, Style};
use kit_base::{exec, jstext, stat_cache, Env};

use crate::js::{pattern, DOT};

const FETCH_TIMEOUT: Duration = Duration::from_secs(4);
const FETCH_MIN_AGE_MS: f64 = 5.0 * 60.0 * 1000.0;
/// How often a running fetch is looked at until it ends or its time is up.
const FETCH_STEP: Duration = Duration::from_millis(20);
pub const WIP_FILES: usize = 12;
pub const WIP_COMMITS: usize = 10;
const UNPUSHED_LINE_MAX: usize = 140;

fn git(repo: &str, args: &[&str], env: &Env) -> String {
    let mut all = vec!["-C", repo];
    all.extend_from_slice(args);
    jstext::trim(&exec::git(&all, repo, env)).to_string()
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
}

/// Uncommitted and unpushed, as raw lines. The whole output is trimmed, so the first line of an unstaged change loses
/// its leading space, as in the JavaScript.
pub fn wip_summary(repo: &str, env: &Env) -> Wip {
    let dirty = git(repo, &["status", "--porcelain"], env);
    let unpushed = git(repo, &["log", "--branches", "--not", "--remotes", "--oneline"], env);
    Wip { clean: dirty.is_empty() && unpushed.is_empty(), dirty: lines(&dirty), unpushed: lines(&unpushed) }
}

/// The HTTPS web base of a remote URL in its common forms.
pub fn web_url(remote: &str) -> Option<String> {
    let forms = [
        pattern!(&format!(r"^git@([^:]+):({DOT}+?)(?:\.git)?$")),
        pattern!(&format!(r"^ssh://(?:[^@]+@)?([^/]+)/({DOT}+?)(?:\.git)?$")),
        pattern!(&format!(r"^https?://(?:[^@]+@)?([^/]+)/({DOT}+?)(?:\.git)?$")),
    ];
    forms.iter().find_map(|re| re.captures(remote).map(|m| format!("https://{}/{}", &m[1], &m[2])))
}

pub fn remote_web_url(root: &str, env: &Env) -> Option<String> {
    web_url(&git(root, &["remote", "get-url", "origin"], env))
}

/// A web permalink to one commit on origin.
pub fn remote_commit_url(root: &str, sha: &str, env: &Env) -> Option<String> {
    let base = remote_web_url(root, env)?;
    (!sha.is_empty()).then(|| format!("{base}/commit/{sha}"))
}

fn fetch_stamp(repo: &str, env: &Env, kit_root: &str) -> String {
    let name = format!("fetched-{}", stat_cache::path_key(repo));
    jspath::join(Style::native(), &[&stat_cache::cache_dir(env, kit_root), &name])
}

pub fn fetch_due(repo: &str, now_ms: i64, env: &Env, kit_root: &str) -> bool {
    fs::metadata(fetch_stamp(repo, env, kit_root)).map_or(true, |m| now_ms as f64 - stat_cache::mtime_ms(&m) >= FETCH_MIN_AGE_MS)
}

/// The stamp only throttles; losing it costs one more fetch.
pub fn stamp_fetch(repo: &str, now_ms: i64, env: &Env, kit_root: &str) {
    let stamp = fetch_stamp(repo, env, kit_root);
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

/// `git fetch --quiet`, ended at its time limit; offline, slow and remote-less all pass quietly.
fn fetch(repo: &str, env: &Env) {
    let mut command = Command::new("git");
    command.args(["-C", repo, "fetch", "--quiet"]).env_clear().envs(env.iter()).current_dir(repo);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let Ok(mut child) = command.spawn() else {
        return;
    };
    let started = Instant::now();
    while let Ok(None) = child.try_wait() {
        if started.elapsed() >= FETCH_TIMEOUT {
            // The child this function started, and no other.
            let _ = child.kill();
            let _ = child.wait();
            return;
        }
        std::thread::sleep(FETCH_STEP);
    }
}

/// Fetches every due repo at once and returns when all have ended.
pub fn fetch_repos(repos: &[String], now_ms: i64, env: &Env, kit_root: &str) {
    let due: Vec<&String> = repos.iter().filter(|r| fetch_due(r, now_ms, env, kit_root)).collect();
    std::thread::scope(|scope| {
        for repo in due {
            scope.spawn(move || {
                fetch(repo, env);
                stamp_fetch(repo, now_ms, env, kit_root);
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

/// Against the upstream; None with no upstream or a detached head. `fetch_first` is the time to fetch at, when due.
pub fn ahead_behind(repo: &str, fetch_first: Option<i64>, env: &Env, kit_root: &str) -> Option<AheadBehind> {
    if let Some(now_ms) = fetch_first.filter(|now| fetch_due(repo, *now, env, kit_root)) {
        fetch(repo, env);
        stamp_fetch(repo, now_ms, env, kit_root);
    }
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
