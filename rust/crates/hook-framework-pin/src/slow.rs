//! The fetch of the submodule's origin main and the conflict forecast (framework-pin/fetch.mjs, forecast.mjs), as one
//! background fact per submodule. The fetch writes git's own refs, objects and FETCH_HEAD; the forecast writes at most
//! the objects of `git merge-tree`.

use std::time::UNIX_EPOCH;

use hook_core::Call;
use hook_file_rules::git_refs::git_dirs;
use hook_session_rules::framework_pin::state::{read_pin_state, PinState};
use hook_session_rules::framework_pin::submodule::broker_holds;
use kit_background_facts::{Facts, Kind, Known, Run};
use kit_base::jspath::{self, Style};
use kit_base::runner::{run_program, Ending, Program};
use kit_base::Env;
use serde_json::{json, Value};

const PIN: Kind = Kind { name: "framework-pin", stale_after_ms: 5 * 60 * 1000, limit_ms: 60_000 };
const FETCH_LIMIT_MS: u64 = 30_000;
const FORECAST_LIMIT_MS: u64 = 20_000;
const MERGE_CLEAN: i32 = 0;
const MERGE_CONFLICTS: i32 = 1;
const HARDENED: [&str; 8] =
    ["-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "-c", "protocol.ext.allow=never", "-c", "core.pager=cat"];
/// A remote URL of the form `helper::address` makes git run a program.
const HELPER_URL: &str = "::";

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Forecast {
    /// Locally edited tracked paths that origin/main also changes.
    pub overlaps: Vec<String>,
    /// Untracked paths that origin/main adds as tracked files.
    pub collisions: Vec<String>,
    /// "clean", "conflicts", "unknown" or "none".
    pub merge: String,
    pub merge_files: Vec<String>,
}

pub struct Slow {
    pub checked: String,
    /// None when the fetch was skipped.
    pub fetch_failed: Option<Option<String>>,
    /// The pin and origin/main the forecast was made for.
    pub gitlink: String,
    pub origin: String,
    pub forecast: Forecast,
}

/// How long ago git last fetched in the checkout, None when it never did.
pub fn ref_age_ms(sub: &str, now_ms: i64) -> Option<i64> {
    let fetch_head = jspath::join(Style::native(), &[&git_dirs(sub)?.own, "FETCH_HEAD"]);
    let at = std::fs::metadata(fetch_head).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((now_ms - i64::try_from(at.as_millis()).ok()?).max(0))
}

/// git in a checkout `read_pin_state` has judged: no program a repository can name is run, and no inherited variable
/// points it at another repository. The user's own configuration, credential helper included, stays.
///
/// hook-session-rules' `safe_git` is not used: it drops every `GIT_*` variable, the SSH command among them, and returns
/// neither git's error text nor its exit status.
fn git(args: &[&str], cwd: &str, env: &Env, limit_ms: u64) -> (Option<i32>, String, String) {
    let mut env = env.clone();
    for name in ["GIT_DIR", "GIT_COMMON_DIR", "GIT_WORK_TREE"] {
        env.remove(name);
    }
    let args = [&HARDENED[..], args].concat();
    let ran = run_program(&Program { program: "git", args: &args, cwd, env: &env, stdin: None, limit_ms: Some(limit_ms) });
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let (code, err) = match ran.ending {
        Ending::Exited(code) => (code, text(&ran.stderr)),
        Ending::TimedOut => (None, "timed out".to_string()),
        Ending::NotStarted(kind) => (None, std::io::Error::from(kind).to_string()),
    };
    (code, text(&ran.stdout), err)
}

/// "" when the fetch worked, else the first line of git's error.
fn fetch(sub: &str, env: &Env, limit_ms: u64) -> String {
    let mut env = env.clone();
    env.set("GIT_TERMINAL_PROMPT", "0");
    env.set("GIT_SSH_COMMAND", "ssh -o BatchMode=yes -o ConnectTimeout=3");
    if git_dirs(sub).is_none_or(|dirs| dirs.remote_urls().iter().any(|url| url.contains(HELPER_URL))) {
        return "not fetched: a remote address names a helper program".to_string();
    }
    // A nested submodule's config is not judged, so the fetch does not enter one.
    let args = ["-C", sub, "fetch", "--quiet", "--no-recurse-submodules", "origin", "main"];
    let (code, _, err) = git(&args, sub, &env, limit_ms);
    if code == Some(0) {
        return String::new();
    }
    err.split('\n').map(str::trim).find(|l| !l.is_empty()).unwrap_or("git fetch failed").to_string()
}

/// What a forecast git may take: its own limit, or what is left of the run.
fn forecast_limit(run: &Run) -> u64 {
    run.left_ms().min(FORECAST_LIMIT_MS)
}

fn paths(run: &Run, state: &PinState, filter: &[&str]) -> Vec<String> {
    let sub = run.repo.as_str();
    let mut args = vec!["--no-optional-locks", "-C", sub, "diff", "--name-only", "-z"];
    args.extend_from_slice(filter);
    args.extend([state.gitlink.as_str(), state.origin.as_str()]);
    git(&args, sub, &run.env, forecast_limit(run)).1.split('\0').filter(|p| !p.is_empty()).map(str::to_string).collect()
}

fn merge_verdict(run: &Run, origin: &str) -> (String, Vec<String>) {
    let sub = run.repo.as_str();
    let args = ["--no-optional-locks", "-C", sub, "merge-tree", "--write-tree", "--name-only", origin, "HEAD"];
    let (code, out, _) = git(&args, sub, &run.env, forecast_limit(run));
    match code {
        Some(MERGE_CLEAN) => ("clean".to_string(), Vec::new()),
        Some(MERGE_CONFLICTS) => {
            let first = out.split("\n\n").next().unwrap_or("");
            let files = first.split('\n').skip(1).filter(|p| !p.is_empty()).map(str::to_string).collect();
            ("conflicts".to_string(), files)
        }
        _ => ("unknown".to_string(), Vec::new()),
    }
}

/// Will bringing origin/main into the submodule collide with what is there? The tree is not touched.
fn forecast(run: &Run, state: &PinState) -> Forecast {
    let mut out = Forecast { merge: "none".to_string(), ..Forecast::default() };
    if state.origin.is_empty() || !state.gitlink_known {
        return out;
    }
    let changed = paths(run, state, &[]);
    let added = paths(run, state, &["--diff-filter=A"]);
    out.overlaps = state.tree.tracked_edits.iter().filter(|p| changed.contains(p)).cloned().collect();
    out.collisions = state.tree.untracked.iter().filter(|p| added.contains(p)).cloned().collect();
    if !state.tree.local_commits.is_empty() {
        (out.merge, out.merge_files) = merge_verdict(run, &state.origin);
    }
    out
}

/// The pin as it is now, None where git may not be run further: the checkout is not verified, or git did not answer.
fn judged(root: &str, sub_path: &str, held: bool, env: &Env) -> Option<PinState> {
    let state = read_pin_state(root, sub_path, held, env);
    (!state.unverified && !state.unread).then_some(state)
}

/// One run: judge the checkout, fetch unless told not to, then forecast from what is there now.
fn work(run: &Run, root: &str, sub_path: &str, name: &str, skip: bool) -> Option<String> {
    let sub = &run.repo;
    let held = broker_holds(root, name).is_some();
    let mut state = judged(root, sub_path, held, &run.env)?;
    let failed = (!skip).then(|| fetch(sub, &run.env, run.left_ms().min(FETCH_LIMIT_MS)));
    if !skip {
        // origin/main may have moved.
        state = judged(root, sub_path, held, &run.env)?;
    }
    let made = if held { Forecast { merge: "none".to_string(), ..Forecast::default() } } else { forecast(run, &state) };
    // A run out of time holds a part answer: the last one stands.
    if run.left_ms() == 0 {
        return None;
    }
    Some(
        json!({ "fetch": failed, "gitlink": state.gitlink, "origin": state.origin, "overlaps": made.overlaps,
            "collisions": made.collisions, "merge": made.merge, "mergeFiles": made.merge_files })
        .to_string(),
    )
}

fn read(known: &Known, now_ms: i64) -> Option<Slow> {
    let value: Value = serde_json::from_str(&known.value).ok()?;
    let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let list = |key: &str| -> Vec<String> {
        value.get(key).and_then(Value::as_array).map_or_else(Vec::new, |a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
    };
    Some(Slow {
        checked: known.checked(now_ms),
        fetch_failed: value.get("fetch").and_then(Value::as_str).map(|reason| (!reason.is_empty()).then(|| reason.to_string())),
        gitlink: text("gitlink"),
        origin: text("origin"),
        forecast: Forecast { overlaps: list("overlaps"), collisions: list("collisions"), merge: text("merge"), merge_files: list("mergeFiles") },
    })
}

/// The last known fetch and forecast of this submodule; a run is started when it is old.
pub fn ask(facts: &Facts, [root, sub_path, name]: [&str; 3], sub: &str, skip: bool, call: &Call) -> Option<Slow> {
    let (root, sub_path, name) = (root.to_string(), sub_path.to_string(), name.to_string());
    let known = facts.ask(&PIN, sub, &call.env, call.clock.now_ms, move |run| work(run, &root, &sub_path, &name, skip))?;
    read(&known, call.clock.now_ms)
}
