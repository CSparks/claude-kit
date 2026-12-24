//! Working-tree and remote state of a repo, and its rendering (hooks/lib/git-state.mjs). An offline or remote-less
//! repo degrades to None or empty.

use std::fs::{self, File, FileTimes};
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use kit_base::jspath::{self, Style};
use kit_base::{jstext, stat_cache, Env};

use crate::js::pattern;

const FETCH_TIMEOUT: Duration = Duration::from_secs(4);
const FETCH_MIN_AGE_MS: f64 = 5.0 * 60.0 * 1000.0;
/// How often a running fetch is looked at until it ends or its time is up.
const FETCH_STEP: Duration = Duration::from_millis(20);
pub const WIP_FILES: usize = 12;
pub const WIP_COMMITS: usize = 10;
const UNPUSHED_LINE_MAX: usize = 140;

const CALL_LIMIT: Duration = Duration::from_secs(30);

/// A git command that asks nobody for anything, takes no index lock and works on the repository `-C` names: an inherited
/// `GIT_DIR` would outrank it, and a bare repository is not discovered.
fn command(repo: &str, args: &[&str], env: &Env) -> Command {
    let mut command = Command::new("git");
    command.args(["-c", "safe.bareRepository=explicit", "-C", repo]).args(args).env_clear().envs(env.iter()).current_dir(repo);
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR", "GIT_INDEX_FILE"] {
        command.env_remove(name);
    }
    command.env("GIT_TERMINAL_PROMPT", "0").env("GIT_OPTIONAL_LOCKS", "0").env("GCM_INTERACTIVE", "never");
    command.stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// The trimmed output, or empty when git failed, could not start or passed its time limit.
pub(crate) fn git(repo: &str, args: &[&str], env: &Env) -> String {
    let Ok(mut child) = command(repo, args, env).stdout(Stdio::piped()).spawn() else {
        return String::new();
    };
    let Some(mut pipe) = child.stdout.take() else {
        return String::new();
    };
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = pipe.read_to_end(&mut bytes).is_ok();
        // The receiver is gone when the limit passed first.
        let _ = send.send(read.then_some(bytes));
    });
    let answer = receive.recv_timeout(CALL_LIMIT);
    if answer.is_err() {
        // The child this function started, and no other.
        let _ = child.kill();
    }
    let ok = child.wait().is_ok_and(|status| status.success());
    match answer {
        Ok(Some(bytes)) if ok => jstext::trim(&String::from_utf8_lossy(&bytes)).to_string(),
        _ => String::new(),
    }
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
    let Ok(mut child) = command(repo, &["fetch", "--quiet"], env).stdout(Stdio::null()).spawn() else {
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
