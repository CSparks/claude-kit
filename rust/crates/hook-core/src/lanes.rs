//! Runs the checks of one event side by side, each hook's riders after it.

use std::panic;
use std::thread;
use std::time::{Duration, Instant};

use kit_base::Env;
use kit_store::hook_limits::hook_limit_ms;

use crate::bounded::{Bounded, Started, Unanswered};
use crate::call::Call;
use crate::check::{script_of, Check, Verdict};

const RULES_APART_ENV: &str = "CLAUDE_KIT_RULES_APART";
const LONGEST_LIMIT_MS: f64 = 600_000.0;

/// A check wired to the event and, after it, the riders due.
pub(crate) struct Lane {
    pub checks: Vec<&'static dyn Check>,
    pub rules_apart: bool,
}

/// A check at work.
struct Going {
    check: &'static dyn Check,
    rider: bool,
    limit: Duration,
    counted: Env,
    started: Instant,
    work: Started<(Verdict, f64)>,
}

/// What came of a check.
pub(crate) struct Ended {
    pub check: &'static dyn Check,
    pub rider: bool,
    pub limit: Duration,
    pub ms: f64,
    pub starts: u32,
    pub result: Result<Verdict, Unanswered>,
}

impl Going {
    fn end(self) -> Ended {
        let Going { check, rider, limit, counted, started, work } = self;
        let (result, ms) = match work.wait_until(started + limit) {
            Ok((verdict, ms)) => (Ok(verdict), ms),
            Err(unanswered) => (Err(unanswered), ms_since(started)),
        };
        Ended { check, rider, limit, ms, starts: counted.starts(), result }
    }
}

/// Work done by the thread that asks for its result, or by one of its own.
pub(crate) enum Lead<'scope, T> {
    Here(Box<dyn FnOnce() -> T + 'scope>),
    Apart(thread::ScopedJoinHandle<'scope, T>),
}

impl<T> Lead<'_, T> {
    /// The result, or the panic of the work.
    pub fn end(self) -> T {
        match self {
            Lead::Here(work) => work(),
            Lead::Apart(thread) => thread.join().unwrap_or_else(|panic| panic::resume_unwind(panic)),
        }
    }
}

pub(crate) fn ms_since(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1e3
}

fn limit_of(check: &dyn Check, call: &Call) -> Duration {
    Duration::from_millis(hook_limit_ms(&script_of(check.name()), &call.env).min(LONGEST_LIMIT_MS) as u64)
}

fn start(bounded: &Bounded, lane: &Lane, at: usize, call: &Call) -> Going {
    let check = lane.checks[at];
    let limit = limit_of(check, call);
    let mut own = call.clone();
    own.env = own.env.counted_apart();
    if lane.rules_apart {
        own.env.set(RULES_APART_ENV, "1");
    }
    let counted = own.env.clone();
    let started = Instant::now();
    own.deadline = started + limit;
    let work = bounded.start(move || {
        let begun = Instant::now();
        let verdict = crate::readings::judged(check, &own);
        (verdict, ms_since(begun))
    });
    Going { check, rider: at > 0, limit, counted, started, work }
}

/// Starts every hook at once and waits for them all; what came of them is in the order of the lanes. The waiting takes a
/// thread only where riders come after a hook while others run.
pub(crate) fn run(bounded: &Bounded, lanes: &[&Lane], call: &Call) -> Vec<Ended> {
    thread::scope(|scope| {
        let running: Vec<Lead<Vec<Ended>>> = lanes
            .iter()
            .map(|lane| {
                let first = start(bounded, lane, 0, call);
                let riders = (1..lane.checks.len()).map(move |at| start(bounded, lane, at, call));
                let in_turn = move || std::iter::once(first).chain(riders).map(Going::end).collect();
                let apart = lane.checks.len() > 1 && lanes.len() > 1;
                if apart { Lead::Apart(scope.spawn(in_turn)) } else { Lead::Here(Box::new(in_turn)) }
            })
            .collect();
        running.into_iter().flat_map(Lead::end).collect()
    })
}
