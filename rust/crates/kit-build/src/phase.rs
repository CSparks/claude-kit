//! What a build is charged while it runs (scripts/broker/build-phase.mjs). A compiling build is charged by what it uses, never
//! under a quarter of its grant, and grows back only into free cores. Once no compiler has run for `SETTLE_MS` and a test
//! program does, it is charged what the tests use and its sources are open.

use std::collections::HashMap;
use std::sync::LazyLock;

use kit_base::process_table::{cpu_ms, rows, tree_of, Row};
use regex::Regex;
use serde_json::json;

use crate::slot::Slot;

pub const POLL_MS: i64 = 5000;
const SETTLE_MS: i64 = 10_000;
const WINDOW_MS: i64 = 20_000;
const SAMPLE_SLACK_MS: i64 = 5000;
const RUN_MIN_CORES: i64 = 2;
const COMPILE_MIN_CORES: i64 = 2;
const FANOUT_SHARE: f64 = 0.25;
const SHRINK_MARGIN: f64 = 1.5;

static RUSTC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(rustc|rustdoc|clippy-driver)(\.exe)?$").expect("fixed pattern"));
static COMPILER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(rustc|rustdoc|clippy-driver|link|lld-link|rust-lld|cc|c\+\+|ld|build[-_]script.*)(\.exe)?$").expect("fixed pattern"));
static TOOL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(cargo|cargo-nextest|nextest|rustup|node|cmd|conhost|sh|bash|powershell|pwsh|git|cl|mspdbsrv)(\.exe)?$").expect("fixed pattern"));

/// What a build's processes are doing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub compiling: bool,
    pub rustc: i64,
    pub testing: bool,
    /// The CPU time each process has used.
    pub cpu_ms: HashMap<u32, u64>,
}

impl Reading {
    fn of(tree: &[&Row], cpu_ms: impl Fn(u32) -> Option<u64>) -> Reading {
        let is = |pattern: &Regex, row: &Row| pattern.is_match(&row.name);
        Reading {
            compiling: tree.iter().any(|row| is(&COMPILER, row)),
            rustc: tree.iter().filter(|row| is(&RUSTC, row)).count() as i64,
            testing: tree.iter().any(|row| !is(&COMPILER, row) && !is(&TOOL, row)),
            cpu_ms: tree.iter().map(|row| (row.pid, cpu_ms(row.pid).unwrap_or(0))).collect(),
        }
    }

    /// `None` when `pid` is gone.
    fn now(pid: u32) -> Option<Reading> {
        let table = rows()?;
        let tree = tree_of(&table, pid);
        (!tree.is_empty()).then(|| Reading::of(&tree, cpu_ms))
    }

    /// The CPU time used since `before`; a new process counts all of its own.
    fn gain(&self, before: &Reading) -> u64 {
        self.cpu_ms.iter().map(|(pid, used)| used.saturating_sub(before.cpu_ms.get(pid).copied().unwrap_or(0))).sum()
    }
}

/// The charge of a compiling build: it follows the average of the last `WINDOW_MS`.
struct Charge {
    granted: i64,
    now: i64,
    samples: Vec<(i64, f64)>,
}

impl Charge {
    fn new(granted: i64) -> Charge {
        Charge { granted, now: granted, samples: Vec::new() }
    }

    fn within(&self, cores: f64) -> i64 {
        let floor = self.granted.min(COMPILE_MIN_CORES.max((self.granted as f64 * FANOUT_SHARE).ceil() as i64));
        (cores.ceil() as i64).max(floor).min(self.granted)
    }

    /// `free` is asked only when the build needs more than it is charged.
    fn after(&mut self, at: i64, cores: f64, rustc: i64, free: impl Fn() -> i64) -> i64 {
        self.samples.retain(|(then, _)| at - then <= WINDOW_MS);
        self.samples.push((at, cores));
        let needed = self.within(cores.max(rustc as f64));
        if needed > self.now {
            self.now = needed.min(self.now + free().max(0));
            return self.now;
        }
        let span = at - self.samples[0].0;
        if span >= WINDOW_MS - SAMPLE_SLACK_MS {
            let area: f64 = self.samples.windows(2).map(|pair| pair[1].1 * (pair[1].0 - pair[0].0) as f64).sum();
            self.now = self.now.min(self.within((area / span as f64 * SHRINK_MARGIN).max(rustc as f64)));
        }
        self.now
    }
}

/// Watches one build's processes and keeps its hold's charge.
pub struct PhaseWatch {
    pid: u32,
    /// The command has a run phase: a helper between two compiler steps is no test.
    tests: bool,
    /// False keeps a compiling build at its whole grant.
    follows_use: bool,
    charge: Charge,
    phase: &'static str,
    quiet_since: Option<i64>,
    before: Option<(i64, Reading)>,
}

impl PhaseWatch {
    pub fn new(pid: u32, tests: bool, follows_use: bool, granted: i64) -> PhaseWatch {
        PhaseWatch { pid, tests, follows_use, charge: Charge::new(granted), phase: "", quiet_since: None, before: None }
    }

    pub fn poll(&mut self, slot: &mut Slot, now_ms: i64, free: impl Fn() -> i64) {
        let Some(seen) = Reading::now(self.pid) else { return };
        if let Some(patch) = self.sample(now_ms, seen, free) {
            slot.update(patch);
        }
    }

    fn sample(&mut self, at: i64, seen: Reading, free: impl Fn() -> i64) -> Option<serde_json::Value> {
        let cores = self.before.as_ref().filter(|(then, _)| at > *then).map_or(0.0, |(then, before)| seen.gain(before) as f64 / (at - then) as f64);
        let used: u64 = seen.cpu_ms.values().sum();
        let (compiling, testing, rustc) = (seen.compiling, seen.testing, seen.rustc);
        self.before = Some((at, seen));
        if compiling {
            self.quiet_since = None;
            if self.phase != "compiling" {
                self.charge = Charge::new(self.charge.granted);
                self.phase = "compiling";
            }
            let jobs = if self.follows_use { self.charge.after(at, cores, rustc, free) } else { self.charge.granted };
            return Some(json!({ "phase": "compiling", "rustc": rustc, "cpuMs": used, "cores": cores, "jobs": jobs }));
        }
        if !(testing && self.tests) || at - *self.quiet_since.get_or_insert(at) < SETTLE_MS {
            return None;
        }
        self.phase = "running";
        let jobs = self.charge.granted.min(RUN_MIN_CORES.max(cores.ceil() as i64));
        Some(json!({ "phase": "running", "rustc": 0, "cpuMs": used, "cores": cores, "jobs": jobs }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(names: &[&str], cpu: u64) -> Reading {
        let rows: Vec<Row> = names.iter().zip(1..).map(|(name, pid)| Row { pid, parent: 0, name: name.to_string() }).collect();
        Reading::of(&rows.iter().collect::<Vec<_>>(), |pid| Some(if pid == 1 { cpu } else { 0 }))
    }

    #[test]
    fn a_compiling_build_is_charged_by_its_use_and_grows_only_into_free_cores() {
        let mut watch = PhaseWatch::new(1, true, true, 12);
        let mut jobs = |second: i64, cpu_s: u64, free: i64| {
            let patch = watch.sample(second * 1000, reading(&["cargo.exe", "rustc.exe"], cpu_s * 1000), || free).unwrap();
            patch["jobs"].as_i64().unwrap()
        };
        // Two cores used on average, so three with the margin.
        assert_eq!([jobs(0, 0, 0), jobs(5, 10, 0), jobs(10, 20, 0), jobs(15, 30, 0)], [12, 12, 12, 3]);
        assert_eq!([jobs(20, 80, 0), jobs(25, 130, 4)], [3, 7], "ten cores needed, four free");
    }

    #[test]
    fn tests_are_a_phase_once_no_compiler_ran_for_a_while() {
        let mut watch = PhaseWatch::new(1, true, true, 12);
        let mut phase = |second: i64, names: &[&str]| watch.sample(second * 1000, reading(names, 0), || 0).map(|patch| (patch["phase"].clone(), patch["jobs"].clone()));
        assert_eq!(phase(0, &["cargo.exe", "rustc.exe"]), Some((json!("compiling"), json!(12))));
        assert_eq!(phase(5, &["cargo.exe", "game-1.exe"]), None);
        assert_eq!(phase(15, &["cargo.exe", "game-1.exe"]), Some((json!("running"), json!(2))));
        assert_eq!(phase(20, &["cargo.exe", "link.exe"]), Some((json!("compiling"), json!(12))));
        assert_eq!(PhaseWatch::new(1, false, true, 12).sample(60_000, reading(&["game-1.exe"], 0), || 0), None);
    }
}
