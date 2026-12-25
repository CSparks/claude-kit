//! How many commits no remote has. Git counts them in the background, once per state of the refs, so a stop never waits for
//! it: the stop after a ref moved says nothing, the next one has the count.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use hook_core::Call;
use hook_file_rules::git_refs::{files_answer, git_dirs};
use kit_background_facts::{Facts, Kind, Run};
use kit_base::exec::git_try;
use kit_base::Env;

/// A state not counted yet is asked again after this.
const UNPUSHED: Kind = Kind { name: "unpushed", stale_after_ms: 5_000, limit_ms: 60_000 };
const MOST_KEPT: usize = 256;

/// `None` when git failed.
fn ask(root: &str, env: &Env, enough: usize) -> Option<usize> {
    let git = |args: &[&str]| Some(git_try(args, root, env)).filter(|done| done.ok).map(|done| done.out);
    let count = git(&["log", "--branches", "--not", "--remotes", "--oneline"])?.lines().count();
    // A repo with no remote has nothing to push to, so the remote is asked only once enough commits are found.
    if count >= enough && git(&["remote"])?.trim().is_empty() {
        return Some(0);
    }
    Some(count)
}

/// The commits a push would take, 0 while they are being counted and for a repo with no remote that holds `enough`.
pub fn count(call: &Call, root: &str, enough: usize, facts: &Facts) -> usize {
    static KEPT: LazyLock<Mutex<HashMap<String, (String, usize)>>> = LazyLock::new(Mutex::default);
    let kept = || KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    // Refs only git can read have no state to compare, so the last count stands in for the present one.
    let now = git_dirs(root).filter(|dirs| files_answer(&call.env) && !dirs.refs_need_git()).map(|dirs| format!("{:x}", dirs.state()));
    let known = kept().get(root).filter(|(then, _)| Some(then) == now.as_ref()).map(|(_, count)| *count);
    if let Some(count) = known {
        return count;
    }
    let here = now.clone().unwrap_or_default();
    let counted = |kind: &Kind| -> Option<usize> {
        let at = here.clone();
        let work = move |run: &Run| ask(&run.repo, &run.env, enough).map(|count| format!("{at} {count}"));
        let known = facts.ask(kind, root, &call.env, call.clock.now_ms, work)?;
        known.value.split_once(' ').filter(|(then, _)| *then == here)?.1.parse().ok()
    };
    // A count of these very refs holds however old it is.
    let ageless = Kind { stale_after_ms: i64::MAX, ..UNPUSHED };
    let Some(count) = now.as_ref().and_then(|_| counted(&ageless)).or_else(|| counted(&UNPUSHED)) else { return 0 };
    if let Some(now) = now {
        let mut kept = kept();
        if kept.len() >= MOST_KEPT {
            kept.clear();
        }
        kept.insert(root.to_string(), (now, count));
    }
    count
}
