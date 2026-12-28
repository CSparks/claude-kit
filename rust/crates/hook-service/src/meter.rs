//! What the service does with the cost of each event: it keeps the times, has a failure and an excess filed once, and gives
//! the main thread the order to review an excess. An answer never waits for the filing and is never refused by it.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Instant;

use hook_core::outcome::{file_tickets, REFUSED};
use hook_core::run::Answered;
use hook_core::runs::{Did, Failure, FILING};
use hook_core::{Budget, Call, Outcome, Run};
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_store::tickets::check_fault::with_context;
use serde_json::Value;

use crate::excess::{Caller, Excesses, Filing, Seen};
use crate::failures::{self, Failures};
use crate::slow_starts;
use crate::times::Times;

/// Files kit tickets for a call and gives one id per ticket, "" where none was filed.
pub type FileTickets = fn(&Call, &[Value]) -> Vec<String>;

const FILING_BUDGET: Budget = Budget { ms: 5_000, starts: 1 };

pub struct Meter {
    pub times: Arc<Times>,
    excesses: Arc<Mutex<Excesses>>,
    failures: Arc<Mutex<Failures>>,
    failure_log: String,
    slow_starts: String,
    file: FileTickets,
}

fn caller_of(call: &Call) -> Caller {
    Caller { session: call.payload.session_id().to_string(), agent: call.agent(), tool: call.payload.tool_name().to_string() }
}

fn locked<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The same number for the same event, tool and arguments.
fn key_of(call: &Call) -> u64 {
    let mut hasher = DefaultHasher::new();
    (call.event(), call.payload.tool_name(), call.work_dir()).hash(&mut hasher);
    call.payload.tool_input().iter().for_each(|(name, value)| (name, value.to_string()).hash(&mut hasher));
    hasher.finish()
}

impl Meter {
    pub fn new(times_file: String) -> Meter {
        Meter::filing_with(times_file, file_tickets)
    }

    pub fn filing_with(times_file: String, file: FileTickets) -> Meter {
        let style = Style::native();
        let beside = |name: &str| jspath::join(style, &[&jspath::dirname(style, &times_file), name]);
        let (failure_log, slow_starts) = (beside(failures::LOG), beside(slow_starts::FILE));
        Meter { times: Arc::new(Times::new(times_file)), excesses: Arc::default(), failures: Arc::default(), failure_log, slow_starts, file }
    }

    /// Records an answered event and gives the answer, with the orders its session is owed.
    pub fn note(&self, call: &Call, answered: Answered) -> Outcome {
        let Answered { outcome, runs, failures, programs, parts } = answered;
        self.file_failures(call, failures);
        let runs = runs.as_slice();
        if runs.is_empty() {
            return outcome;
        }
        let caller = caller_of(call);
        self.times.add(call.clock.now_ms, call.event(), &caller, runs, &programs, &parts);
        if is_gate_dry_run(&call.env) {
            return outcome;
        }
        let hears = caller.agent.is_empty() && (outcome.status == REFUSED || call.event().carries_context());
        let call_key = key_of(call);
        let late_starts = slow_starts::late(&self.slow_starts, call.clock.now_ms, call.event(), runs);
        let mut excesses = locked(&self.excesses);
        let notices = if hears { excesses.take_notices(&caller.session) } else { Vec::new() };
        let seen = Seen { at_ms: call.clock.now_ms, event: call.event(), caller, call_key, runs };
        let mut filings = excesses.see(&seen);
        filings.extend(excesses.slow_start(&seen, late_starts));
        drop(excesses);
        self.file_reviews(call, filings);
        told(call, outcome, &notices)
    }

    fn file_reviews(&self, call: &Call, filings: Vec<Filing>) {
        let (excesses, now_ms) = (Arc::clone(&self.excesses), call.clock.now_ms);
        let tickets = filings.iter().map(|one| one.ticket.clone()).collect();
        self.file_apart(call, tickets, move |ids| {
            let mut excesses = locked(&excesses);
            filings.iter().zip(ids).for_each(|(one, id)| excesses.filed(one.review, id, now_ms));
        });
    }

    fn file_failures(&self, call: &Call, found: Vec<Failure>) {
        if found.is_empty() {
            return;
        }
        let project = jspath::basename(Style::native(), &call.cwd);
        let now_ms = call.clock.now_ms;
        let found = locked(&self.failures).unfiled(found, now_ms);
        let tickets = found.iter().map(|one| failures::ticket(one, project)).collect();
        let (failures, log) = (Arc::clone(&self.failures), self.failure_log.clone());
        self.file_apart(call, tickets, move |ids| {
            found.iter().for_each(|one| failures::keep(&log, one, now_ms));
            let mut failures = locked(&failures);
            found.iter().zip(ids).filter(|(_, id)| id.is_empty()).for_each(|(one, _)| failures.lost(failures::key(one), now_ms));
        });
    }

    /// Files on a thread of its own, one program for all, and tells `filed` one id per ticket, "" where none was filed. The
    /// program has its own row in the times.
    fn file_apart(&self, call: &Call, tickets: Vec<Value>, filed: impl FnOnce(&[String]) + Send + 'static) {
        if tickets.is_empty() {
            return;
        }
        let (mut call, file, times) = (call.clone(), self.file, Arc::clone(&self.times));
        call.env = call.env.counted_apart();
        // Without a thread nothing is filed or told; the times still show an excess.
        let _ = thread::Builder::new().name("file-tickets".into()).spawn(move || {
            let started = Instant::now();
            let mut ids = file(&call, &tickets);
            let run = Run { hook: FILING, ms: started.elapsed().as_secs_f64() * 1e3, starts: call.env.starts(), budget: FILING_BUDGET, did: Did::Nothing };
            times.add(call.clock.now_ms, call.event(), &caller_of(&call), &[run], &[], &[]);
            ids.resize(tickets.len(), String::new());
            filed(&ids);
        });
    }
}

fn told(call: &Call, mut outcome: Outcome, notices: &[String]) -> Outcome {
    if notices.is_empty() {
        return outcome;
    }
    let text = notices.join("\n");
    if outcome.status == REFUSED {
        outcome.stderr.push_str(&format!("\n{text}\n"));
    } else {
        outcome.stdout = with_context(&outcome.stdout, call.event().name(), &text);
    }
    outcome
}
