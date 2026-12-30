//! Answers one event: runs its checks side by side, each check's riders after it, records what they did and merges their
//! outcomes (hooks/compat-core.mjs and hooks/lib/shared-run/run-shared.mjs).

use std::panic::{self, AssertUnwindSafe};
use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use kit_base::excluded_trees;
use kit_base::file_memo::FileMemo;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, time};
use kit_store::cache::pending;
use kit_store::frameworks::block_once::first_sighting;
use kit_store::registry;
use regex::Regex;
use serde_json::{json, Value};

use crate::bounded::{Bounded, Unanswered};
use crate::budget::Budget;
use crate::call::Call;
use crate::check::{script_of, unsettled, Check, Verdict};
use crate::far_path;
use crate::heartbeat;
use crate::lanes::{self, ms_since, Ended, Lane, Lead};
use crate::merge::{self, merge, Row};
use crate::unrewritten::under_auto;
use crate::outcome::{outcome_of, Outcome, REFUSED};
use crate::payload::Event;
use crate::riders;
use crate::runs::{Did, Failure, FailureCause, Run, SHARED_FACTS, WHOLE_EVENT};
use crate::strictness::{self, Refusal};
use crate::wiring;

/// What a check gets to settle a call it did not finish, or one that another check refused.
const SETTLE_TIME: Duration = Duration::from_secs(5);
const DETAIL_LINES: usize = 3;
const HOURS_PER_DAY: i64 = 24;
const FAILING_OPEN: &str = "failing open";
const OLD_ROWS: &str = "the work-item database had not read the newest changes yet, so this event was checked against tickets and decisions as they were before them.";
const CHECKED_SINCE: &str = "CHECKED SINCE THIS SESSION STARTED, and new against what the start said:";

static BLOCKED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u:\b)BLOCKED(?-u:\b)").expect("a fixed pattern"));

/// The ported checks and the work they left running. One value serves every session.
pub struct Runner {
    checks: Vec<&'static dyn Check>,
    bounded: Bounded,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotAnswered {
    /// These hooks of the event have no port.
    Unported(Vec<&'static str>),
    /// The core itself failed, so some check's answer is lost.
    Broken,
}

/// The answer of an event, and what it took.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answered {
    pub outcome: Outcome,
    /// What each hook cost, the whole event after them. Empty where nothing ran.
    pub runs: Vec<Run>,
    pub failures: Vec<Failure>,
    /// The programs a slow event started (`Env::programs`); empty for any other.
    pub programs: Vec<String>,
    /// What the parts the checks timed took (`Env::parts`).
    pub parts: Vec<(&'static str, f64)>,
}

/// An event that took this long tells which programs it started.
const SLOW_EVENT_MS: f64 = 1000.0;

/// Which of an event's checks run: all, those the harness waits for, or the bookkeeping behind the answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Whole,
    Now,
    After,
}

struct Ran {
    row: Row,
    run: Run,
    failures: Vec<Failure>,
}

fn failure(check: &dyn Check, cause: FailureCause, detail: impl ToString) -> Failure {
    Failure { hook: check.name(), check: check.check_id().to_string(), cause, place: String::new(), detail: detail.to_string() }
}

/// The outcome of a verdict and its faults. The agent is told each fault by the shape of its ticket, which is filed later.
fn told(check: &dyn Check, verdict: Verdict, call: &Call) -> (Outcome, Vec<Failure>) {
    let failures = match &verdict {
        Err(error) => vec![failure(check, FailureCause::Fault, error)],
        Ok(answer) => answer.faults.iter().map(|one| Failure { check: one.check.clone(), ..failure(check, FailureCause::Fault, &one.message) }).collect(),
    };
    let shapes = |tickets: &[Value]| tickets.iter().map(|ticket| ticket["shape"].as_str().unwrap_or("").to_string()).collect();
    (outcome_of(check, verdict, call, &shapes), failures)
}

/// What a matcher is held against: the tool of a tool event, the source of a SessionStart.
fn subject_of(call: &Call) -> &str {
    if call.event() == Event::SessionStart { call.payload.source() } else { call.payload.tool_name() }
}

fn in_excluded_tree(call: &Call) -> bool {
    static ROOTS: FileMemo<Vec<String>> = FileMemo::new();
    let file = registry::registry_path(&call.env);
    let roots = ROOTS.try_get(&file, || {
        let read = registry::read_registry(&file);
        if read.unreadable { Err(()) } else { Ok(excluded_trees::excluded_roots(&json!({ "excluded": read.excluded }))) }
    });
    // The checks run while the registry cannot be read, as in the moment another program writes it.
    let Ok(roots) = roots else { return false };
    let paths = [Some(call.payload.cwd()), Some(call.cwd.as_str()), Some(call.payload.file_path())];
    excluded_trees::excluded_among(&paths, &roots, &call.cwd).is_some()
}

impl Runner {
    pub fn new(checks: Vec<&'static dyn Check>) -> Runner {
        Runner { checks, bounded: Bounded::default() }
    }

    fn check(&self, hook: &str) -> Option<&'static dyn Check> {
        self.checks.iter().copied().find(|check| check.name() == hook)
    }

    /// Checks past their limit that still run.
    pub fn abandoned(&self) -> usize {
        self.bounded.abandoned()
    }

    /// Threads started so far to run checks.
    pub fn threads_started(&self) -> u64 {
        self.bounded.threads_started()
    }

    /// The hooks and riders of an event that have no port. The event is answered here only when there are none.
    pub fn unported(&self, event: Event, subject: &str) -> Vec<&'static str> {
        let wired = wiring::hooks_for(event, subject);
        let all = wired.iter().flat_map(|w| std::iter::once(w.hook).chain(riders::riders_for(event, w.hook).map(|r| r.hook)));
        all.filter(|hook| self.check(hook).is_none()).collect()
    }

    fn lanes(&self, call: &Call) -> Vec<Lane> {
        let now = SystemTime::now();
        wiring::hooks_for(call.event(), subject_of(call))
            .iter()
            .filter_map(|wired| {
                let mut checks = vec![self.check(wired.hook)?];
                let due = riders::riders_for(call.event(), wired.hook).filter(|rider| riders::due_now(rider, &call.env, now));
                checks.extend(due.filter_map(|rider| self.check(rider.hook)));
                Some(Lane { checks, rules_apart: wired.rules_apart })
            })
            .collect()
    }

    /// The lanes that run first, then the rest side by side; after a wait the rest get the time it has become and learn
    /// the facts of the event anew.
    fn run_lanes<'l>(&self, lanes: impl Iterator<Item = &'l Lane>, call: &Call) -> Vec<Ended> {
        let (first, rest): (Vec<&Lane>, Vec<&Lane>) = lanes.partition(|lane| lane.checks[0].runs_first());
        let mut ended = lanes::run(&self.bounded, &first, call);
        let waited: u32 = first.iter().map(|lane| lane.checks[0].waited_ms(call)).sum();
        let mut later = call.clone();
        if waited > 0 {
            later.clock.now_ms += i64::from(waited);
            later.env = call.env.for_event();
        }
        ended.extend(lanes::run(&self.bounded, &rest, &later));
        ended
    }

    /// Whether a part of this event is bookkeeping that runs after the answer.
    pub fn has_after_answer(&self, call: &Call) -> bool {
        self.lanes(call).iter().any(|lane| lane.checks[0].after_answer(call.event()))
    }

    /// The event's answer. With an error nothing judged the event: the caller has the JavaScript hooks answer it.
    pub fn answer(&self, call: &Call) -> Result<Answered, NotAnswered> {
        self.answer_part(call, Part::Whole)
    }

    /// One part of the event's checks; [`Part::Now`] and then [`Part::After`] together are the whole.
    pub fn answer_part(&self, call: &Call, part: Part) -> Result<Answered, NotAnswered> {
        let started = Instant::now();
        let unported = self.unported(call.event(), subject_of(call));
        if !unported.is_empty() {
            return Err(NotAnswered::Unported(unported));
        }
        if in_excluded_tree(call) {
            return Ok(Answered::default());
        }
        if let Some(path) = far_path::far_path(call) {
            return Ok(if part == Part::After { Answered::default() } else { refused_unread(path, call) });
        }
        let mut call = call.clone();
        call.env = call.env.for_event();
        // A git ended with the session holds no index lock.
        call.env.set("GIT_OPTIONAL_LOCKS", "0");
        let mut lanes = self.lanes(&call);
        if part != Part::After {
            heartbeat::record(&call.env, &call.payload, lanes.iter().flat_map(|lane| &lane.checks).map(|check| check.name()));
        }
        // Check by check: a rider of a deferred check may hold the stop, so it stays with the answer.
        if part != Part::Whole {
            let event = call.event();
            lanes.iter_mut().for_each(|lane| lane.checks.retain(|check| check.after_answer(event) == (part == Part::After)));
            lanes.retain(|lane| !lane.checks.is_empty());
        }

        let all = || self.run_lanes(lanes.iter(), &call);
        let ended = panic::catch_unwind(AssertUnwindSafe(all)).map_err(|_| NotAnswered::Broken)?;
        let mut ran = self.settle_all(ended, &call).ok_or(NotAnswered::Broken)?;
        let failures = ran.iter_mut().flat_map(|one| std::mem::take(&mut one.failures)).collect();
        record_refusals(&mut ran, &call);
        let (mut rows, mut runs): (Vec<Row>, Vec<Run>) = ran.into_iter().map(|one| (one.row, one.run)).unzip();
        // Notices said once are left to the part whose answer is read.
        if part != Part::After {
            rows.extend(told_of_old_rows(&call));
            rows.extend(told_since_the_start(&call));
        }
        let outcome = under_auto(&call.payload, call.event(), merge(call.event(), &rows, call.payload.tool_input()));
        if outcome.status == REFUSED {
            let until = Instant::now() + SETTLE_TIME;
            let tell = |check: &'static dyn Check| {
                let call = call.clone();
                self.bounded.start(move || {
                    check.call_refused(&call);
                    if let Some(second) = crate::readings::second_call(&call) {
                        check.call_refused(&second);
                    }
                })
            };
            let settling: Vec<_> = lanes.iter().flat_map(|lane| &lane.checks).map(|check| tell(*check)).collect();
            settling.into_iter().for_each(|one| drop(one.wait_until(until)));
        }
        if !runs.is_empty() {
            let of_event = |hook, ms, starts| Run { hook, ms, starts, budget: Budget::ORDINARY, did: Did::Nothing };
            if call.env.shared_starts() > 0 {
                runs.push(of_event(SHARED_FACTS, 0.0, call.env.shared_starts()));
            }
            let starts = runs.iter().map(|run| run.starts).sum();
            if part != Part::After {
                runs.push(of_event(WHOLE_EVENT, ms_since(started), starts));
            }
        }
        let programs = if ms_since(started) >= SLOW_EVENT_MS { call.env.programs() } else { Vec::new() };
        Ok(Answered { outcome, runs, failures, programs, parts: call.env.parts() })
    }

    /// The outcomes in the order of the checks, `None` when settling one failed. A check that left its call open, which
    /// takes time to settle, holds up no other.
    fn settle_all(&self, ended: Vec<Ended>, call: &Call) -> Option<Vec<Ran>> {
        thread::scope(|scope| {
            let settling: Vec<_> = ended
                .into_iter()
                .map(|one| {
                    let slow = one.result.is_err();
                    let settle = move || self.settled(one, call);
                    if slow { Lead::Apart(scope.spawn(settle)) } else { Lead::Here(Box::new(settle)) }
                })
                .collect();
            panic::catch_unwind(AssertUnwindSafe(|| settling.into_iter().map(Lead::end).collect())).ok()
        })
    }

    fn settled(&self, one: Ended, call: &Call) -> Ran {
        let Ended { check, rider, limit, ms, starts, result } = one;
        let did = result.as_ref().ok().map(Did::of);
        let (outcome, mut failures) = self.settle(check, result, limit, call);
        if failures.is_empty() && outcome.stderr.contains(FAILING_OPEN) {
            let said: Vec<&str> = jstext::trim(&outcome.stderr).split('\n').take(DETAIL_LINES).collect();
            failures.push(failure(check, FailureCause::FailedOpen, said.join(" | ")));
        }
        let did = did.unwrap_or(if outcome.status == REFUSED { Did::Refused } else { Did::Warned });
        let run = Run { hook: check.name(), ms, starts, budget: check.budget_for(call), did };
        Ran { row: Row { hook: check.name().to_string(), rider, outcome }, run, failures }
    }

    fn settle(&self, check: &'static dyn Check, ended: Result<Verdict, Unanswered>, limit: Duration, call: &Call) -> (Outcome, Vec<Failure>) {
        let (what, failed) = match ended {
            Ok(verdict) => return told(check, verdict, call),
            Err(Unanswered::Crashed(crash)) => {
                let what = format!("{} crashed: {}", script_of(check.name()), crash.text);
                (what, Failure { place: crash.place, ..failure(check, FailureCause::Crash, crash.text) })
            }
            Err(Unanswered::TimedOut) => {
                let what = format!("{} passed its {} ms limit", script_of(check.name()), limit.as_millis());
                (format!("{what} and was left behind"), failure(check, FailureCause::TimeLimit, what))
            }
        };
        let mut own = call.clone();
        own.deadline = Instant::now() + SETTLE_TIME;
        let settled = self.bounded.run(SETTLE_TIME, move || check.at_limit(&own));
        let answer = settled.unwrap_or_else(|_| unsettled(check.name(), check.check_id()));
        let closed = answer.is_refusal();
        let (mut outcome, mut failures) = told(check, Ok(answer), call);
        if !closed {
            outcome.stderr.push_str(&format!("hook service: {what}; {FAILING_OPEN}\n"));
        }
        failures.push(failed);
        (outcome, failures)
    }
}

/// The answer for a path no check opens: a refusal before the tool runs, nothing after it.
fn refused_unread(path: &str, call: &Call) -> Answered {
    if call.event() != Event::PreToolUse {
        return Answered::default();
    }
    let outcome = Outcome { status: REFUSED, stderr: far_path::refusal(path), ..Outcome::default() };
    let run = Run { hook: far_path::CHECK_ID, ms: 0.0, starts: 0, budget: Budget::ORDINARY, did: Did::Refused };
    let mut ran = [Ran { row: Row { hook: far_path::CHECK_ID.to_string(), rider: false, outcome }, run, failures: Vec::new() }];
    record_refusals(&mut ran, call);
    let [ran] = ran;
    Answered { outcome: merge(call.event(), &[ran.row], call.payload.tool_input()), runs: vec![ran.run], ..Answered::default() }
}

/// Said when a check judged by items the database had not read anew, at most once an hour in a session.
fn told_of_old_rows(call: &Call) -> Option<Row> {
    let hour = (call.clock.now_ms * HOURS_PER_DAY / time::MS_PER_DAY).to_string();
    let is_due = pending::read_behind(&call.env) && first_sighting(&format!("cache-behind-{}", call.payload.session_id()), &hour, &call.env);
    is_due.then(|| merge::notice(call.event(), OLD_ROWS))
}

/// What the background found since the session's start that the start did not say. The main thread hears it, once.
fn told_since_the_start(call: &Call) -> Option<Row> {
    let event = call.event();
    if event == Event::SessionStart || !event.carries_context() || !call.agent().is_empty() {
        return None;
    }
    let lines = kit_background_facts::news(call.payload.session_id(), call.clock.now_ms);
    (!lines.is_empty()).then(|| merge::context(event, &format!("{CHECKED_SINCE}\n  {}", lines.join("\n  "))))
}

/// Records each refusal, and opens a subagent's repeat of a habit with what to do instead.
fn record_refusals(ran: &mut [Ran], call: &Call) {
    let from = if call.payload.cwd().is_empty() { &call.cwd } else { call.payload.cwd() };
    let project = jspath::basename(Style::native(), from);
    for one in ran.iter_mut().filter(|one| one.row.outcome.status == REFUSED) {
        let text = &one.row.outcome.stderr;
        let line = text.split('\n').find(|line| BLOCKED.is_match(line)).or_else(|| jstext::trim(text).split('\n').next()).unwrap_or("");
        let refusal = Refusal {
            session: call.payload.session_id().to_string(),
            agent: call.agent(),
            check: strictness::check_id_of(text, &one.row.hook),
        };
        let lead = if refusal.agent.is_empty() { None } else { strictness::subagent_lead(&strictness::read_events(&call.env), &refusal) };
        strictness::record_block(&call.env, &refusal, project, line, call.clock.now_ms);
        if let Some(lead) = lead {
            one.row.outcome.stderr = format!("{lead}\n{text}");
        }
    }
}
