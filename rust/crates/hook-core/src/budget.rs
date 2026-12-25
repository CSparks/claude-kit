//! What a hook may cost, and when more than that is an excess. Every number of the speed rules stands here.
//!
//! The run limits are above every minute of 14 days of transcripts (415 files, 91,028 tool calls, 2026-12-24): one agent
//! made at most 63 calls in a minute, minutes with 4 agents or more had at most 21 per agent, and no agent made the same
//! call more than 5 times in a minute.

/// When cost or count is an excess, whose cause is reviewed at once.
#[derive(Clone, Copy, Debug)]
pub struct ExcessLimits {
    /// Runs over their budget count this far back; an agent seen in this time is live.
    pub window_ms: i64,
    /// So many of a hook's runs in that time, and at least half of them, are over the budget: one slow run is no excess.
    pub over_runs: usize,
    /// Runs of one hook on one event in a minute: the first number and the second for each live agent.
    pub runs_per_minute: usize,
    pub runs_per_agent: usize,
    /// The same call by one agent in a minute.
    pub same_call: usize,
    /// So many session starts in `starts_ms` took longer than `start_ms`, all their hooks together.
    pub slow_starts: usize,
    pub start_ms: f64,
    pub starts_ms: i64,
    /// Another hook past the same kind of limit this soon joins the open review for as long: one loaded machine is one
    /// cause. A filing that failed is tried again after it.
    pub joins_ms: i64,
    /// An excess gone for this long and back is a new one.
    pub recurs_ms: i64,
    /// A review older than this no longer covers a new excess.
    pub reviewed_ms: i64,
}

pub const EXCESS: ExcessLimits = ExcessLimits {
    window_ms: 5 * 60_000,
    over_runs: 5,
    runs_per_minute: 45,
    runs_per_agent: 25,
    same_call: 10,
    slow_starts: 2,
    start_ms: 3_000.0,
    starts_ms: 24 * 60 * 60_000,
    joins_ms: 10 * 60_000,
    recurs_ms: 60 * 60_000,
    reviewed_ms: 24 * 60 * 60_000,
};

/// The cost of one run on the ordinary path. A run over it is recorded, never stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub ms: u32,
    pub starts: u32,
}

impl Budget {
    /// Reads of a few files and no program.
    pub const ORDINARY: Budget = Budget { ms: 50, starts: 0 };

    pub fn is_passed_by(self, ms: f64, starts: u32) -> bool {
        self.is_slow(ms) || starts > self.starts
    }

    pub fn is_slow(self, ms: f64) -> bool {
        ms > f64::from(self.ms)
    }
}
