//! The run that works out one submodule's report, with the fetch of its origin main and the conflict forecast
//! (framework-pin/fetch.mjs, forecast.mjs). The fetch writes git's own refs, objects and FETCH_HEAD; the forecast writes
//! at most the objects of `git merge-tree`.

use std::time::UNIX_EPOCH;

use hook_file_rules::git_refs::git_dirs;
use hook_session_rules::framework_pin::state::{read_pin_state, PinState};
use hook_session_rules::framework_pin::submodule::broker_holds;
use kit_background_facts::Run;
use kit_base::jspath::{self, Style};
use kit_base::runner::{run_program, Ending, Program};
use kit_base::Env;
use kit_store::frameworks::frameworks::{frameworks_for, Framework};

use crate::consumers::other_consumer_pins;
use crate::delta::{pin_delta, Delta};
use crate::render::{render, Block};
use crate::wiring::hook_wiring_line;

const FETCH_LIMIT_MS: u64 = 30_000;
const FORECAST_LIMIT_MS: u64 = 20_000;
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
    /// The files a merge of the local commits would conflict in, None when it conflicts nowhere or git could not say.
    pub conflicts: Option<Vec<String>>,
}

/// How long ago a fetch in the checkout last succeeded, None when none is on record. A failed one empties FETCH_HEAD
/// and sets its time, so an empty file says nothing.
pub fn ref_age_ms(sub: &str, now_ms: i64) -> Option<i64> {
    let fetch_head = jspath::join(Style::native(), &[&git_dirs(sub)?.own, "FETCH_HEAD"]);
    let meta = std::fs::metadata(fetch_head).ok().filter(|meta| meta.len() > 0)?;
    let at = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((now_ms - i64::try_from(at.as_millis()).ok()?).max(0))
}

/// git in a checkout `read_pin_state` has judged: no program a repository can name is run, and no inherited variable
/// points it at another repository. The user's own configuration, credential helper included, stays.
///
/// hook-session-rules' `safe_git` is not used: it drops every `GIT_*` variable, the SSH command among them, and returns
/// neither git's error text nor its exit status.
fn git(args: &[&str], cwd: &str, env: &Env, limit_ms: u64) -> (Option<i32>, String, String) {
    let env = env.git_by_folder();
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

fn merge_conflicts(run: &Run, origin: &str) -> Option<Vec<String>> {
    let sub = run.repo.as_str();
    let args = ["--no-optional-locks", "-C", sub, "merge-tree", "--write-tree", "--name-only", origin, "HEAD"];
    let (code, out, _) = git(&args, sub, &run.env, forecast_limit(run));
    let first = out.split("\n\n").next().unwrap_or("");
    (code == Some(MERGE_CONFLICTS)).then(|| first.split('\n').skip(1).filter(|p| !p.is_empty()).map(str::to_string).collect())
}

/// Will bringing origin/main into the submodule collide with what is there? The tree is not touched.
fn forecast(run: &Run, state: &PinState) -> Forecast {
    let mut out = Forecast::default();
    if state.origin.is_empty() || !state.gitlink_known {
        return out;
    }
    let changed = paths(run, state, &[]);
    let added = paths(run, state, &["--diff-filter=A"]);
    out.overlaps = state.tree.tracked_edits.iter().filter(|p| changed.contains(p)).cloned().collect();
    out.collisions = state.tree.untracked.iter().filter(|p| added.contains(p)).cloned().collect();
    if !state.tree.local_commits.is_empty() {
        out.conflicts = merge_conflicts(run, &state.origin);
    }
    out
}

/// One run in the submodule `run.repo` of `root`: judge the checkout, fetch unless told not to, judge it again, then compare
/// and forecast from what is there now. A checkout that is not verified gets no git after its first judgement.
pub fn report(run: &Run, root: &str, sub_path: &str, framework: &Framework, frameworks: &str) -> Option<Vec<String>> {
    let (sub, env) = (&run.repo, &run.env);
    let name = framework.submodule.as_deref().unwrap_or("");
    let held = broker_holds(root, name).is_some();
    let answers = |state: &PinState| !state.unverified && !state.unread;
    let mut state = read_pin_state(root, sub_path, held, env);
    let may_fetch = env.get("CLAUDE_KIT_PIN_FETCH") != Some("0") && answers(&state);
    let fetched = may_fetch.then(|| fetch(sub, env, run.left_ms().min(FETCH_LIMIT_MS)));
    if may_fetch {
        // origin/main may have moved.
        state = read_pin_state(root, sub_path, held, env);
    }
    let is_behind = state.gitlink_known && !state.origin.is_empty() && state.behind > 0;
    let delta = if is_behind { pin_delta(root, sub, &state.gitlink, &state.origin, env) } else { Delta::default() };
    let forecast = if held || !answers(&state) { Forecast::default() } else { forecast(run, &state) };
    let others = other_consumer_pins(root, framework, &|path| frameworks_for(path, frameworks), env);
    let hooks = if state.unverified { String::new() } else { hook_wiring_line(root, sub_path, frameworks, env) };
    // A run out of time holds a part answer: the last one stands.
    if run.left_ms() == 0 {
        return None;
    }
    Some(render(&Block {
        name,
        state: &state,
        delta: &delta,
        fetched: fetched.as_deref(),
        forecast: &forecast,
        held,
        others: &others,
        hooks: &hooks,
        fetch_age_ms: ref_age_ms(sub, run.now_ms),
        sub_path,
    }))
}
