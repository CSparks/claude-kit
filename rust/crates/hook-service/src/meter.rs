//! What the service does with the cost of each event: it keeps the times, has an excess filed once, and gives the main thread
//! the order to review it. An answer never waits for the filing and is never refused by it.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use hook_core::outcome::{file_tickets, REFUSED};
use hook_core::{Call, Outcome, Run};
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_store::tickets::check_fault::with_context;
use serde_json::Value;

use crate::excess::{Caller, Excesses, Filing, Seen};
use crate::times::Times;

/// Files kit tickets for a call and gives one id per ticket, "" where none was filed.
pub type FileTickets = fn(&Call, &[Value]) -> Vec<String>;

pub struct Meter {
    pub times: Times,
    excesses: Arc<Mutex<Excesses>>,
    pub file: FileTickets,
}

fn locked(excesses: &Mutex<Excesses>) -> MutexGuard<'_, Excesses> {
    excesses.lock().unwrap_or_else(PoisonError::into_inner)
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
        Meter { times: Times::new(times_file), excesses: Arc::default(), file }
    }

    /// Records the runs of an answered event and gives the answer, with the orders its session is owed.
    pub fn note(&self, call: &Call, outcome: Outcome, runs: &[Run]) -> Outcome {
        if runs.is_empty() {
            return outcome;
        }
        let caller = Caller { session: call.payload.session_id().to_string(), agent: call.agent(), tool: call.payload.tool_name().to_string() };
        self.times.add(call.clock.now_ms, call.event(), &caller, runs);
        if is_gate_dry_run(&call.env) {
            return outcome;
        }
        let hears = caller.agent.is_empty() && (outcome.status == REFUSED || call.event().carries_context());
        let call_key = key_of(call);
        let mut excesses = locked(&self.excesses);
        let notices = if hears { excesses.take_notices(&caller.session) } else { Vec::new() };
        let filings = excesses.see(&Seen { at_ms: call.clock.now_ms, event: call.event(), caller, call_key, runs });
        drop(excesses);
        self.file_reviews(call, filings);
        told(call, outcome, &notices)
    }

    /// One program for all tickets of the event, on a thread of its own.
    fn file_reviews(&self, call: &Call, filings: Vec<Filing>) {
        if filings.is_empty() {
            return;
        }
        let (call, excesses, file) = (call.clone(), Arc::clone(&self.excesses), self.file);
        // Without a thread the review stays unfiled and is not told; the times still show it.
        let _ = thread::Builder::new().name("file-excess".into()).spawn(move || {
            let tickets: Vec<Value> = filings.iter().map(|one| one.ticket.clone()).collect();
            let ids = file(&call, &tickets);
            let mut excesses = locked(&excesses);
            filings.iter().enumerate().for_each(|(i, one)| excesses.filed(one.review, ids.get(i).map_or("", String::as_str)));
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
