//! Stop (hooks/hydrate-cache.mjs): the query cache of the ticket stores is brought up to date. The cache is SQLite and
//! the script that fills it stays JavaScript; this port answers the question "is it already current?" from file times and
//! starts the JavaScript hook only when it cannot prove that. Nothing is ever refused.

mod fresh;

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::jspath::{self, Style};
use kit_base::runner::{run_program, Ending, Program};
use kit_base::{jstext, paths};

pub const CHECK: &dyn Check = &HydrateCache;

const SCRIPT: [&str; 2] = ["hooks", "hydrate-cache.mjs"];

pub struct HydrateCache;

impl Check for HydrateCache {
    fn name(&self) -> &'static str {
        "hydrate-cache"
    }

    fn check_id(&self) -> &'static str {
        "cache-refresh"
    }

    fn run(&self, call: &Call) -> Verdict {
        if !paths::adopted(&paths::git_root(call.work_dir(), &call.env)) || fresh::is_current(call) || call.time_is_up() {
            return Ok(Answer::pass());
        }
        refresh(call)
    }
}

/// Runs the JavaScript hook and passes on what it said.
fn refresh(call: &Call) -> Verdict {
    let script = jspath::join(Style::native(), &[&call.kit_root, SCRIPT[0], SCRIPT[1]]);
    let payload = jstext::to_json(call.payload.value());
    let ran = run_program(&Program {
        program: "node",
        args: &[&script],
        cwd: call.work_dir(),
        env: &call.env,
        stdin: Some(payload.as_bytes()),
        limit_ms: Some(u64::try_from(call.time_left().as_millis()).unwrap_or(u64::MAX)),
    });
    match ran.ending {
        Ending::Exited(Some(0)) => Ok(Answer::pass()
            .print(&String::from_utf8_lossy(&ran.stdout))
            .note(&String::from_utf8_lossy(&ran.stderr))),
        // The core has stopped waiting; an unfinished refresh is redone at the next stop.
        Ending::TimedOut => Ok(Answer::pass()),
        Ending::Exited(code) => Err(format!("{} ended with {code:?}: {}", SCRIPT[1], String::from_utf8_lossy(&ran.stderr)).into()),
        Ending::NotStarted(kind) => Err(format!("node could not be started: {kind}").into()),
    }
}
