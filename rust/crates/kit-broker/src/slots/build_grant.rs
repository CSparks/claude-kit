//! How many cores of the machine budget one build may take (scripts/broker/build-grant.mjs).
//!
//! A build that finds the machine idle is always granted, so a low-memory box never starves the first build. A running
//! build cannot give cores back, so while a hold is past `LONG_HOLD_MS` one slice of `OVERFLOW_CORES` starts beside it.

use serde_json::Value;

use super::iso_time::date_parse;
use crate::jobs::JOB_MEM_GIB;
use crate::js_value;

pub const MIN_ELASTIC_GRANT: i64 = 4;
/// A build this young is not yet visible in the free memory, so it is charged for it.
pub const RAMP_MS: i64 = 60_000;
pub const LONG_HOLD_MS: i64 = 5 * 60_000;
pub const OVERFLOW_CORES: i64 = MIN_ELASTIC_GRANT;
pub const GIB: f64 = (1u64 << 30) as f64;
const JOB_MEM_BYTES: f64 = JOB_MEM_GIB as f64 * GIB;

/// What a build asks for. An elastic one starts on what is free once `MIN_ELASTIC_GRANT` cores are.
#[derive(Clone, Copy, Debug)]
pub struct Ask {
    pub cores: i64,
    pub elastic: bool,
}

/// The machine as a build finds it.
#[derive(Clone, Copy, Debug)]
pub struct Room<'a> {
    pub budget: i64,
    pub holds: &'a [Value],
    /// Infinite when there is no reading.
    pub commit_free: f64,
    pub now_ms: i64,
}

fn age_ms(hold: &Value, now_ms: i64) -> Option<i64> {
    hold.get("ts").and_then(Value::as_str).and_then(date_parse).map(|ts| now_ms - ts)
}

pub fn is_long_hold(hold: &Value, now_ms: i64) -> bool {
    age_ms(hold, now_ms).is_some_and(|age| age >= LONG_HOLD_MS)
}

/// The cores a record names, `budget` when it names none.
pub fn cores_of(record: &Value, budget: i64) -> i64 {
    let named = js_value::number(record.get("jobs"));
    if named.is_nan() || named == 0.0 { budget } else { named as i64 }
}

impl Ask {
    /// What the queued `ticket` asks for.
    pub fn of(ticket: &Value, budget: i64) -> Ask {
        Ask { cores: cores_of(ticket, budget), elastic: js_value::truthy(ticket.get("elastic")) }
    }

    /// The fewest cores it starts on.
    pub fn least(&self, budget: i64) -> i64 {
        let want = self.cores.min(budget).max(1);
        if self.elastic { want.min(MIN_ELASTIC_GRANT) } else { want }
    }
}

impl Room<'_> {
    pub fn taken(&self) -> i64 {
        self.holds.iter().map(|hold| cores_of(hold, self.budget)).sum()
    }

    /// The cores the free commit memory allows beside the holds.
    pub fn memory_cores(&self) -> f64 {
        let unseen: i64 = self.holds.iter().filter(|h| age_ms(h, self.now_ms).is_some_and(|age| age < RAMP_MS)).map(|h| cores_of(h, self.budget)).sum();
        ((self.commit_free - unseen as f64 * JOB_MEM_BYTES).max(0.0) / JOB_MEM_BYTES).floor()
    }

    /// The cores granted, 0 to wait.
    pub fn grant(&self, ask: Ask) -> i64 {
        let want = ask.cores.min(self.budget).max(1);
        let taken = self.taken();
        if taken == 0 {
            return want;
        }
        let ceiling = self.budget + if self.holds.iter().any(|h| is_long_hold(h, self.now_ms)) { OVERFLOW_CORES } else { 0 };
        let room = ((ceiling - taken) as f64).min(self.memory_cores()) as i64;
        if room >= ask.least(self.budget) { want.min(room) } else { 0 }
    }
}
