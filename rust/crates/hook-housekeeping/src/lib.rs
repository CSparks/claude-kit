//! SessionStart and Stop (hooks/housekeeping.mjs): the due reviews and the closure nags. Informational, never blocks.
//! Plain output at Stop reaches the transcript alone.

mod lines;
mod session;

use hook_core::{Answer, Budget, Call, Check, Event, Verdict};
use hook_reply_rules::stop::{or_empty, turn_store};
use kit_base::runner::{run_program, Program};
use kit_store::cache::Unavailable;
use kit_store::closure_scans::{scan_review_queue, scan_stale_doing_tickets, StaleDoing};
use serde_json::json;

pub const CHECK: &dyn Check = &Housekeeping;

const REVIEW_DAYS: i64 = 7;
const UNPUSHED_NAG: usize = 3;
const DOING_STALE_MS: f64 = 2.0 * 60.0 * 60.0 * 1000.0;
const DOING_LIST_MAX: usize = 4;
const MS_PER_HOUR: f64 = 3_600_000.0;
const GIT_LIMIT_MS: u64 = 5_000;
/// The process scan and the sweep of dead publish copies.
const AT_START: Budget = Budget { ms: 5_000, starts: 3 };
/// The unpushed commits and, when there are several, whether the repo has a remote: a git each.
const AT_STOP: Budget = Budget { ms: 400, starts: 2 };

pub struct Housekeeping;

/// `/name`, or `$name` under Codex.
pub(crate) fn command(call: &Call, name: &str) -> String {
    let sigil = if call.env.non_empty("PLUGIN_ROOT").is_some() { '$' } else { '/' };
    format!("{sigil}{name}")
}

/// A database read, empty for a project that holds no items.
pub(crate) fn read<T: Default>(call: &Call, root: &str, found: Result<T, Unavailable>) -> Result<T, String> {
    or_empty(&call.env, root, found).map_err(|e| e.to_string())
}

fn stale_doing(found: &StaleDoing) -> String {
    let hours = (found.oldest_ms / MS_PER_HOUR).round();
    if found.count <= DOING_LIST_MAX && !found.ids.is_empty() {
        return format!("{} zombie `doing` ({}), oldest ~{hours}h", found.count, found.ids.join(", "));
    }
    format!("{} zombie `doing` tickets, oldest ~{hours}h", found.count)
}

pub(crate) fn doing(call: &Call, root: &str) -> Result<Option<String>, String> {
    let found = read(call, root, scan_stale_doing_tickets(&call.env, root, DOING_STALE_MS, call.clock.now_ms, call.clock.utc_offset_secs))?;
    Ok((found.count > 0).then(|| stale_doing(&found)))
}

fn git(call: &Call, root: &str, args: &[&str]) -> String {
    let all: Vec<&str> = ["-C", root].into_iter().chain(args.iter().copied()).collect();
    let ran = run_program(&Program { program: "git", args: &all, cwd: root, env: &call.env, stdin: None, limit_ms: Some(GIT_LIMIT_MS) });
    if ran.succeeded() { String::from_utf8_lossy(&ran.stdout).trim().to_string() } else { String::new() }
}

fn closing(call: &Call, root: &str, messages: &mut Vec<String>) -> Result<(), String> {
    // A repo with no remote has nothing to push to, so the remote is asked only once enough commits are found.
    let unpushed = git(call, root, &["log", "--branches", "--not", "--remotes", "--oneline"]).lines().count();
    if unpushed >= UNPUSHED_NAG && !git(call, root, &["remote"]).is_empty() {
        messages.push(format!("{unpushed} unpushed commit(s) on this repo — push at the task boundary (cross-machine rewind point)."));
    }
    let queue = read(call, root, scan_review_queue(&call.env, root, call.clock.now_ms))?;
    let turns = turn_store(call);
    if let Some(before) = turns.read(root, "").and_then(|state| state.get("review")?.as_u64()) {
        if queue.count as u64 > before {
            messages.push(format!("Review queue GREW this turn ({before} → {}) — these wait on YOUR `{}`, not on me.", queue.count, command(call, "done")));
        }
    }
    turns.write(root, &json!({ "review": queue.count }), "");
    if let Some(line) = doing(call, root)? {
        messages.push(format!("ZOMBIE DOING: {line} — flip to `todo` (if bailed) or `review` (if done): node <kit>/scripts/t.mjs status <id> todo"));
    }
    Ok(())
}

impl Check for Housekeeping {
    fn name(&self) -> &'static str {
        "housekeeping"
    }

    fn check_id(&self) -> &'static str {
        "housekeeping"
    }

    fn budget_for(&self, call: &Call) -> Budget {
        if call.event() == Event::Stop { AT_STOP } else { AT_START }
    }

    fn run(&self, call: &Call) -> Verdict {
        if call.event() != Event::Stop {
            return Ok(session::start(call));
        }
        let mut messages = Vec::new();
        let (memory, maintenance) = lines::review_ages(call);
        if memory >= REVIEW_DAYS {
            messages.push(format!("Memory review is still overdue ({memory}d). Present the rundown before ending."));
        }
        if maintenance >= REVIEW_DAYS {
            messages.push(format!("Maintenance review is still overdue ({maintenance}d). Present the gaps summary before ending."));
        }
        let mut answer = Answer::pass();
        let root = call.root();
        if call.adopted() {
            if let Err(error) = closing(call, &root, &mut messages) {
                answer = answer.fault("stop-closure", error);
            }
        }
        if messages.is_empty() {
            return Ok(answer);
        }
        let listed: Vec<String> = messages.iter().map(|m| format!("  - {m}")).collect();
        Ok(answer.print(&format!("[housekeeping] pending before end-of-session:\n{}\n", listed.join("\n"))))
    }
}
