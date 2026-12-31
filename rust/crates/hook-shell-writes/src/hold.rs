//! PreToolUse (Bash, PowerShell), and its end: no shell command rewrites a work tree a running build compiles (KIT-D240).
//! `rewrites` says which trees the line writes. While a build compiles one, the call waits as an edit does
//! (`hook_holder_beat::hold_wait`) and is refused at the limit. It then marks each tree, which a build that asks from now
//! on waits for, until the call ends. A line that may build leaves no mark: its own build would wait for it. A command
//! whose writes cannot be told is not held; beside a build of its tree it leaves one log line.
//!
//! This check ends before the others of the event start, so they judge the tree as it is after a wait. A command that can
//! discard work is not run on the heels of one: held edits land as the build ends, and the command sent again is judged
//! with them in the tree.

use std::convert::Infallible;

use hook_core::{Answer, Budget, Call, Check, CheckError, Event, Verdict};
use hook_holder_beat::hold_wait::{wait, waited_ms, End, Taken, Waiter};
use hook_holder_beat::wait_log::{outcome, WaitLog, LOG_CHECK};
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_broker::slots::admitted_edit::{mark_tree, unmark_call};
use kit_broker::slots::build_write_hold::{describe_hold, HoldContext};
use kit_broker::slots::tree_hold::{compiling_trees, is_queued_ahead_of_trees, Tree};
use kit_broker::slots::write_window::{open_tree_window, Place, REFUSED_WINDOW_S};
use kit_shell::shell_segments::shell_of_tool;
use kit_store::tool_writes::writer_id;
use serde_json::Value;

use crate::batch_removal;
use crate::rewrites::{read, root_of, Line, RealDisk, Rewrites};

pub const HOLD: &dyn Check = &ShellHold;

const CHECK_ID: &str = "checkout-holder";
const BUDGET_MS: u32 = 100;
/// A writer id no build carries, so the queued builds of every writer count.
const NO_WRITER: &str = "-";
/// Commands that put in source no check has read, which `source-shell-write` reports once they ran.
const PATCHERS: [&str; 2] = ["git apply", "git am"];
const BY_EDIT: &str = " Better not: a patch put in by git counts as source written by hand (check-id source-shell-write). Make its changes with Edit and Write, or land a backed-up patch with land-patch.";

pub struct ShellHold;

struct ShellWaiter<'a> {
    call: &'a Call,
    seen: Rewrites,
    writer: String,
    now: i64,
}

fn place(call: &Call) -> Place<'_> {
    Place { cwd: &call.cwd, env: &call.env }
}

fn context(call: &Call, now_ms: i64) -> HoldContext<'_> {
    HoldContext { cwd: &call.cwd, env: &call.env, kit_root: &call.kit_root, now_ms, unreachable: &|_| false }
}

fn rewrites_of(call: &Call) -> Rewrites {
    let shell = shell_of_tool(call.payload.tool_name());
    read(&Line { command: call.payload.command(), shell, cwd: call.work_dir(), kit_root: &call.kit_root, env: &call.env, disk: &RealDisk })
}

impl<'a> ShellWaiter<'a> {
    /// Whether the call is marked while it runs: a mark is removed by the call's id, and a dry run leaves none.
    fn marks(&self) -> bool {
        !self.seen.may_build && !self.call.payload.tool_use_id().is_empty() && !is_gate_dry_run(&self.call.env)
    }

    fn unmark(&self) {
        unmark_call(self.call.payload.tool_use_id(), place(self.call));
    }

    fn verbs(&self) -> String {
        self.seen.verbs.join(", ")
    }

    fn log(&self) -> WaitLog<'a> {
        let tree = self.seen.trees.first().map_or("", |tree| tree.root.as_str());
        WaitLog::shell(self.call, tree, &self.verbs(), &self.call.agent())
    }

    fn close(&self, seconds: u64) {
        for tree in &self.seen.trees {
            // A window that cannot be written only lets a later build go first.
            let _ = open_tree_window(tree, &self.writer, seconds, self.now, place(self.call));
        }
    }

    fn refuse(&self, after: &str, hold: &Value) -> String {
        let roots: Vec<&str> = self.seen.trees.iter().map(|tree| tree.root.as_str()).collect();
        format!(
            "BLOCKED: a cargo build compiles files of {} {after}, so `{}` was not run (check-id {CHECK_ID}): {}. Run it again.{}",
            roots.join(" and "),
            self.verbs(),
            describe_hold(hold, self.now).replace(['\r', '\n'], " "),
            self.better_way()
        )
    }

    /// What to do instead of a command whose result another check then reports (KIT-T2651).
    fn better_way(&self) -> &'static str {
        if self.seen.verbs.iter().any(|verb| PATCHERS.contains(&verb.as_str())) { BY_EDIT } else { "" }
    }

    fn wait_out(mut self, hold: Value) -> Answer {
        let call = self.call;
        let mut begun = self.log();
        begun.begin(&hold);
        // The same id ends the record.
        let waited = wait(call, &mut self, hold);
        let (hold, seconds) = (waited.hold, waited.elapsed.as_secs());
        let (ended, mut answer) = match waited.end {
            End::Free if self.seen.discards => {
                self.unmark();
                // The command sent again goes ahead of a build that asks meanwhile.
                self.close(REFUSED_WINDOW_S);
                let better = self.better_way();
                let text = format!("BLOCKED: the build has ended; run it again (check-id {CHECK_ID}): `{}` can discard work written during the wait.{better}", self.verbs());
                (outcome::RUN_AGAIN, Answer::refuse(text))
            }
            End::Free => (if self.marks() { outcome::RAN } else { outcome::RAN_UNMARKED }, Answer::pass()),
            End::Refused(never) => match never {},
            End::Stopped => {
                self.unmark();
                self.close(0);
                (outcome::STOPPED, Answer::refuse(self.refuse("and the turn was stopped during the wait", &hold)))
            }
            End::Failed(error) => {
                self.unmark();
                let answer = Answer::refuse(self.refuse(&format!("and the wait failed after {seconds} s"), &hold));
                (outcome::FAILED, answer.fault(CHECK_ID, error))
            }
            End::AtCap => {
                self.unmark();
                // The command sent again goes ahead of a build that asks meanwhile.
                self.close(REFUSED_WINDOW_S);
                let ended = if call.time_is_up() { outcome::FAILED } else { outcome::AT_CAP };
                (ended, Answer::refuse(self.refuse(&format!("after a {seconds} s wait"), &hold)))
            }
        };
        if let Some(error) = begun.end(ended, self.now, Some(&hold), &[]) {
            answer = answer.fault(LOG_CHECK, error);
        }
        answer
    }
}

impl Waiter for ShellWaiter<'_> {
    type Refusal = Infallible;

    fn set_now(&mut self, now_ms: i64) {
        self.now = now_ms;
    }

    fn keep_open(&mut self) {
        self.close(REFUSED_WINDOW_S);
    }

    fn queued_ahead(&mut self) -> Result<bool, CheckError> {
        Ok(is_queued_ahead_of_trees(&self.seen.trees, NO_WRITER, self.call.clock.now_ms, context(self.call, self.now))?)
    }

    fn compiled(&mut self) -> Result<Option<Value>, CheckError> {
        Ok(compiling_trees(&self.seen.trees, context(self.call, self.now))?)
    }

    /// Marks each tree, then looks for a build that took its hold since the last look.
    fn take(&mut self) -> Result<Taken<Infallible>, CheckError> {
        if let Some(hold) = self.compiled()? {
            return Ok(Taken::Held(hold));
        }
        if !self.marks() {
            return Ok(Taken::Free);
        }
        for tree in &self.seen.trees {
            mark_tree(tree, &self.writer, self.call.payload.tool_use_id(), self.now, place(self.call))?;
        }
        Ok(match self.compiled()? {
            Some(hold) => {
                self.unmark();
                Taken::Held(hold)
            }
            None => Taken::Free,
        })
    }
}

/// The log line of a command that is not held, beside a build of the tree it runs in.
fn count_unheld(call: &Call, word: &str) -> Result<Answer, CheckError> {
    let Some(root) = root_of(&RealDisk, call.work_dir(), &call.env) else { return Ok(Answer::pass()) };
    let tree = Tree { root, recursive: false };
    let Some(hold) = compiling_trees(std::slice::from_ref(&tree), context(call, call.clock.now_ms))? else { return Ok(Answer::pass()) };
    Ok(match WaitLog::shell(call, &tree.root, word, &call.agent()).unheld(&hold) {
        Some(error) => Answer::pass().fault(LOG_CHECK, error),
        None => Answer::pass(),
    })
}

fn before(call: &Call) -> Verdict {
    if call.payload.session_id().is_empty() {
        return Ok(Answer::pass());
    }
    let writer = writer_id(call.payload.session_id(), &call.agent());
    if let Some(text) = batch_removal::refusal(call, &writer, CHECK_ID) {
        return Ok(Answer::refuse(text));
    }
    let seen = rewrites_of(call);
    if seen.trees.is_empty() {
        return match &seen.unknown {
            Some(word) => count_unheld(call, word),
            None => Ok(Answer::pass()),
        };
    }
    let mut waiter = ShellWaiter { call, seen, writer, now: call.clock.now_ms };
    Ok(match waiter.take()? {
        Taken::Free => Answer::pass(),
        Taken::Held(hold) => waiter.wait_out(hold),
        Taken::Refused(never) => match never {},
    })
}

impl Check for ShellHold {
    fn name(&self) -> &'static str {
        "shell-hold"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn runs_first(&self) -> bool {
        true
    }

    fn waited_ms(&self, call: &Call) -> u32 {
        waited_ms(call)
    }

    fn budget(&self) -> Budget {
        Budget { ms: BUDGET_MS, starts: 0 }
    }

    fn run(&self, call: &Call) -> Verdict {
        if call.event() == Event::PreToolUse {
            return before(call);
        }
        // A background call goes on after this: its mark lapses on its own.
        let background = call.payload.tool_input().get("run_in_background").is_some_and(|flag| flag == true);
        if !background && !is_gate_dry_run(&call.env) {
            unmark_call(call.payload.tool_use_id(), place(call));
        }
        Ok(Answer::pass())
    }

    /// The call another check refused never runs, so no build waits for it.
    fn call_refused(&self, call: &Call) {
        if call.event() == Event::PreToolUse && !is_gate_dry_run(&call.env) {
            unmark_call(call.payload.tool_use_id(), place(call));
        }
    }

    /// A check cut off or crashed lets no rewrite into a build.
    fn at_limit(&self, call: &Call) -> Answer {
        if call.event() != Event::PreToolUse {
            return Answer::pass();
        }
        let seen = rewrites_of(call);
        if seen.trees.is_empty() {
            return Answer::pass();
        }
        match compiling_trees(&seen.trees, context(call, call.clock.now_ms)) {
            Ok(Some(hold)) => {
                let waiter = ShellWaiter { call, seen, writer: String::new(), now: call.clock.now_ms };
                Answer::refuse(waiter.refuse("and the check was cut off", &hold))
            }
            _ => Answer::pass(),
        }
    }
}
