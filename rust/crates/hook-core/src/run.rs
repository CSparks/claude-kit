//! Answers one event: runs its checks side by side, each check's riders after it, records what they did and merges their
//! outcomes (hooks/compat-core.mjs and hooks/lib/shared-run/run-shared.mjs).

use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use kit_base::excluded_trees;
use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_store::hook_limits::{fails_closed, hook_limit_ms};
use kit_store::registry;
use regex::Regex;
use serde_json::{json, Value};

use crate::bounded::{Bounded, Unanswered};
use crate::call::Call;
use crate::check::{script_of, unsettled, Check};
use crate::heartbeat;
use crate::merge::{merge, Row};
use crate::outcome::{outcome_of, Filer, Outcome, CRASHED, REFUSED};
use crate::payload::Event;
use crate::riders;
use crate::strictness::{self, Refusal};
use crate::wiring;

const RULES_APART_ENV: &str = "CLAUDE_KIT_RULES_APART";
const LONGEST_LIMIT_MS: f64 = 600_000.0;
/// What a check gets to settle a call it did not finish, or one that another check refused.
const SETTLE_TIME: Duration = Duration::from_secs(5);
const DETAIL_LINES: usize = 3;
const FAILING_OPEN: &str = "failing open";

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

/// A check wired to the event and, after it, the riders due.
struct Lane {
    checks: Vec<&'static dyn Check>,
    rules_apart: bool,
}

struct Ran {
    row: Row,
    /// Why the check gave no answer of its own.
    failure: Option<String>,
}

/// What a matcher is held against: the tool of a tool event, the source of a SessionStart.
fn subject_of(call: &Call) -> &str {
    if call.event() == Event::SessionStart { call.payload.source() } else { call.payload.tool_name() }
}

fn limit_of(check: &dyn Check, call: &Call) -> Duration {
    Duration::from_millis(hook_limit_ms(&script_of(check.name()), &call.env).min(LONGEST_LIMIT_MS) as u64)
}

fn in_excluded_tree(call: &Call) -> bool {
    let known = registry::read_registry(&registry::registry_path(&call.env));
    let roots = excluded_trees::excluded_roots(&json!({ "excluded": known.excluded }));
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

    /// The event's answer. With an error nothing judged the event: the caller has the JavaScript hooks answer it. `file`
    /// files kit tickets.
    pub fn answer(&self, call: &Call, file: Filer) -> Result<Outcome, NotAnswered> {
        let unported = self.unported(call.event(), subject_of(call));
        if !unported.is_empty() {
            return Err(NotAnswered::Unported(unported));
        }
        if in_excluded_tree(call) {
            return Ok(Outcome::default());
        }
        let mut call = call.clone();
        // A git ended with the session holds no index lock.
        call.env.set("GIT_OPTIONAL_LOCKS", "0");
        let lanes = self.lanes(&call);
        lanes.iter().flat_map(|lane| &lane.checks).for_each(|check| heartbeat::record(&call.env, &call.payload, check.name()));

        let ended: Vec<Option<Vec<Ran>>> = thread::scope(|scope| {
            let running: Vec<_> = lanes.iter().map(|lane| scope.spawn(|| self.run_lane(lane, &call, file))).collect();
            running.into_iter().map(|lane| lane.join().ok()).collect()
        });
        let Some(ended) = ended.into_iter().collect::<Option<Vec<_>>>() else { return Err(NotAnswered::Broken) };
        let mut ran: Vec<Ran> = ended.into_iter().flatten().collect();
        report_failures(&ran, &call, file);
        record_refusals(&mut ran, &call);
        if ran.iter().any(|one| one.row.outcome.status == REFUSED) {
            for check in lanes.iter().flat_map(|lane| lane.checks.iter().copied()) {
                let call = call.clone();
                let _ = self.bounded.run(check.name(), SETTLE_TIME, move || check.call_refused(&call));
            }
        }
        let rows: Vec<Row> = ran.into_iter().map(|one| one.row).collect();
        Ok(merge(call.event(), &rows, call.payload.tool_input()))
    }

    fn run_lane(&self, lane: &Lane, call: &Call, file: Filer) -> Vec<Ran> {
        let run = |(i, check): (usize, &&'static dyn Check)| {
            let (outcome, failure) = self.run_check(*check, lane.rules_apart, call, file);
            Ran { row: Row { hook: check.name().to_string(), rider: i > 0, outcome }, failure }
        };
        lane.checks.iter().enumerate().map(run).collect()
    }

    fn run_check(&self, check: &'static dyn Check, rules_apart: bool, call: &Call, file: Filer) -> (Outcome, Option<String>) {
        let limit = limit_of(check, call);
        let mut own = call.clone();
        own.deadline = Instant::now() + limit;
        if rules_apart {
            own.env.set(RULES_APART_ENV, "1");
        }
        match self.bounded.run(check.name(), limit, move || check.run(&own)) {
            Ok(verdict) => (outcome_of(check, verdict, call, file), None),
            Err(Unanswered::Crashed(why)) if fails_closed(&script_of(check.name())) => {
                (self.at_limit(check, &format!("{} crashed: {why}", script_of(check.name())), call, file), Some(why))
            }
            Err(Unanswered::Crashed(why)) => {
                let outcome = Outcome { status: CRASHED, stdout: String::new(), stderr: format!("{}: {why}\n", script_of(check.name())) };
                (outcome, Some(why))
            }
            Err(Unanswered::TimedOut) => {
                let what = format!("{} passed its {} ms limit", script_of(check.name()), limit.as_millis());
                (self.at_limit(check, &what, call, file), Some(what))
            }
        }
    }

    fn at_limit(&self, check: &'static dyn Check, what: &str, call: &Call, file: Filer) -> Outcome {
        let mut own = call.clone();
        own.deadline = Instant::now() + SETTLE_TIME;
        let settled = self.bounded.run(check.name(), SETTLE_TIME, move || check.at_limit(&own));
        let answer = settled.unwrap_or_else(|_| unsettled(check.name(), check.check_id()));
        let closed = answer.is_refusal();
        let mut outcome = outcome_of(check, Ok(answer), call, file);
        if !closed {
            outcome.stderr.push_str(&format!("hook service: {what} and was left behind; {FAILING_OPEN}\n"));
        }
        outcome
    }
}

/// Files each check that crashed, ran out of time or said it failed open, as one ticket per hook.
fn report_failures(ran: &[Ran], call: &Call, file: Filer) {
    let project = jspath::basename(Style::native(), &call.cwd);
    let tickets: Vec<Value> = ran
        .iter()
        .filter(|one| one.failure.is_some() || one.row.outcome.stderr.contains(FAILING_OPEN))
        .map(|one| {
            let script = script_of(&one.row.hook);
            let said = || jstext::trim(&one.row.outcome.stderr).split('\n').take(DETAIL_LINES).collect::<Vec<_>>().join(" | ");
            json!({
                "shape": format!("hook-error:{script}"),
                "title": format!("hook {script} crashed or failed open"),
                "detail": one.failure.clone().unwrap_or_else(said),
                "project": project,
            })
        })
        .collect();
    if !tickets.is_empty() {
        file(&tickets);
    }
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
