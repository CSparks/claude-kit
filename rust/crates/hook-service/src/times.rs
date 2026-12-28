//! What every hook cost: one line per answered event, kept in memory and appended in batches, and the table made of them.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use hook_core::runs::{Did, FILING, SHARED_FACTS, WHOLE_EVENT};
use hook_core::{Event, Run};
use kit_base::iso_time::iso_string;
use kit_base::jstext;
use serde_json::{json, Value};

use crate::excess::Caller;
use crate::files::lines_of;

/// Lines held at most; the request that fills it writes them.
const BATCH: usize = 500;
/// A file this large becomes the older of the two kept, which replaces the one before.
const MOST_BYTES: u64 = 24 * 1024 * 1024;
const MINUTE_MS: i64 = 60_000;
const HOUR_MS: f64 = 3_600_000.0;
const ID_SHOWN: usize = 8;

pub struct Times {
    file: String,
    held: Mutex<Vec<String>>,
    /// A line has been recorded since the process began.
    recorded: AtomicBool,
}

fn older(file: &str) -> String {
    format!("{file}.1")
}

impl Times {
    pub fn new(file: String) -> Times {
        Times { file, held: Mutex::default(), recorded: AtomicBool::new(false) }
    }

    /// `programs` are those a slow event started and `parts` what its checks timed; a line without any has no such field.
    /// The first line a process records is marked `first`: it paid for everything the later ones find kept.
    pub fn add(&self, at_ms: i64, event: Event, caller: &Caller, runs: &[Run], programs: &[String], parts: &[(&str, f64)]) {
        let hundredths = |ms: f64| (ms * 100.0).round() / 100.0;
        let runs: Vec<Value> =
            runs.iter().map(|run| json!([run.hook, hundredths(run.ms), run.starts, run.did.name(), run.is_over()])).collect();
        let mut line = json!({ "at": at_ms, "event": event.name(), "tool": caller.tool, "session": caller.session, "agent": caller.agent, "runs": runs });
        if !programs.is_empty() {
            line["programs"] = json!(programs);
        }
        if !parts.is_empty() {
            line["parts"] = Value::Object(parts.iter().map(|(name, ms)| ((*name).to_string(), json!(hundredths(*ms)))).collect());
        }
        if !self.recorded.swap(true, Ordering::Relaxed) {
            line["first"] = json!(true);
        }
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.push(jstext::to_json(&line));
        let full = held.len() >= BATCH;
        drop(held);
        if full {
            self.flush();
        }
    }

    /// Drops what is held: the events of a self-check are nobody's.
    pub fn forget(&self) {
        self.held.lock().unwrap_or_else(PoisonError::into_inner).clear();
        self.recorded.store(false, Ordering::Relaxed);
    }

    /// Appends what is held. Times that cannot be written are lost: no hook waits for them.
    pub fn flush(&self) {
        let held = std::mem::take(&mut *self.held.lock().unwrap_or_else(PoisonError::into_inner));
        if held.is_empty() {
            return;
        }
        if fs::metadata(&self.file).is_ok_and(|meta| meta.len() >= MOST_BYTES) {
            let _ = fs::rename(&self.file, older(&self.file));
        }
        let text = held.join("\n") + "\n";
        let _ = OpenOptions::new().create(true).append(true).open(&self.file).and_then(|mut file| file.write_all(text.as_bytes()));
    }
}

#[derive(Default)]
struct Hook {
    ms: Vec<f64>,
    starts: u64,
    over: usize,
    acted: usize,
    minutes: HashMap<i64, HashMap<String, usize>>,
}

fn short(id: &str) -> String {
    id.chars().take(ID_SHOWN).collect()
}

impl Hook {
    fn add(&mut self, at_ms: i64, who: &str, run: &[Value]) {
        self.ms.push(run.get(1).and_then(Value::as_f64).unwrap_or(0.0));
        self.starts += run.get(2).and_then(Value::as_u64).unwrap_or(0);
        self.acted += usize::from(run.get(3).and_then(Value::as_str).is_some_and(|did| did != Did::Nothing.name()));
        self.over += usize::from(run.get(4) == Some(&Value::Bool(true)));
        *self.minutes.entry(at_ms / MINUTE_MS).or_default().entry(who.to_string()).or_default() += 1;
    }

    /// The value below which `part` of the sorted times lie.
    fn at(&self, part: f64) -> f64 {
        let rank = (self.ms.len() as f64 * part).ceil() as usize;
        self.ms.get(rank.saturating_sub(1)).copied().unwrap_or(0.0)
    }

    fn peak(&self) -> (usize, String) {
        let busiest = self.minutes.iter().max_by_key(|(minute, callers)| (callers.values().sum::<usize>(), **minute));
        let Some((minute, callers)) = busiest else { return (0, String::new()) };
        let count = callers.values().sum();
        let driver = callers.iter().max_by_key(|(who, runs)| (**runs, who.as_str()));
        let text = driver.map_or_else(String::new, |(who, runs)| format!("{who}: {runs} of {count} at {}", iso_string(minute * MINUTE_MS).get(..16).unwrap_or("")));
        (count, text)
    }
}

/// The table of the recorded `lines`, the hook with the highest median first, the whole event last.
pub fn table<S: AsRef<str>>(lines: impl IntoIterator<Item = S>) -> String {
    let mut hooks: BTreeMap<String, Hook> = BTreeMap::new();
    let (mut first, mut last, mut events) = (i64::MAX, i64::MIN, 0);
    for line in lines {
        // A line cut off by the end of the machine's power is none.
        let Ok(line) = serde_json::from_str::<Value>(line.as_ref()) else { continue };
        let text = |key: &str| line.get(key).and_then(Value::as_str).unwrap_or("");
        let (Some(at_ms), Some(runs)) = (line.get("at").and_then(Value::as_i64), line.get("runs").and_then(Value::as_array)) else { continue };
        let agent = if text("agent").is_empty() { "main".to_string() } else { short(text("agent")) };
        let tool = if text("tool").is_empty() { text("event") } else { text("tool") };
        let who = format!("{}/{agent}/{tool}", short(text("session")));
        (first, last, events) = (first.min(at_ms), last.max(at_ms), events + 1);
        for run in runs.iter().filter_map(Value::as_array) {
            hooks.entry(run.first().and_then(Value::as_str).unwrap_or("").to_string()).or_default().add(at_ms, &who, run);
        }
    }
    if events == 0 {
        return "No hook has been timed yet.\n".to_string();
    }
    let hours = ((last - first) as f64 / HOUR_MS).max(1.0);
    let mut rows: Vec<(String, Hook)> = hooks.into_iter().collect();
    rows.iter_mut().for_each(|(_, hook)| hook.ms.sort_by(f64::total_cmp));
    let of_event = |name: &str| [WHOLE_EVENT, SHARED_FACTS, FILING].contains(&name);
    rows.sort_by(|(a, x), (b, y)| of_event(a).cmp(&of_event(b)).then(y.at(0.5).total_cmp(&x.at(0.5))).then(a.cmp(b)));

    let mut out = format!("{events} events from {} to {} (UTC); times in ms, highest median first\n", iso_string(first), iso_string(last));
    let _ = writeln!(
        out,
        "{:<28} {:>8} {:>8} {:>8} {:>7} {:>9} {:>9} {:>9} {:>8} {:>7} {:>9}  peak minute driven by (session/agent/tool)",
        "hook", "runs", "runs/h", "peak/min", "acted", "median", "p90", "max", "programs", "over", "total s"
    );
    for (name, hook) in &rows {
        let (runs, (peak, driver)) = (hook.ms.len(), hook.peak());
        let _ = writeln!(
            out,
            "{name:<28} {runs:>8} {:>8.0} {peak:>8} {:>6.1}% {:>9.2} {:>9.2} {:>9.2} {:>8} {:>7} {:>9.1}  {driver}",
            runs as f64 / hours,
            100.0 * hook.acted as f64 / runs as f64,
            hook.at(0.5),
            hook.at(0.9),
            hook.at(1.0),
            hook.starts,
            hook.over,
            hook.ms.iter().sum::<f64>() / 1e3
        );
    }
    out + "acted: refused, warned or changed the call. over: runs past the hook's time or program budget.\n"
}

/// The table of what is on disk; a running service adds its latest minute later.
pub fn printed(file: &str) -> String {
    table(lines_of(&older(file)).chain(lines_of(file)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;
    use hook_core::Budget;

    const START: i64 = 1_800_000_000_000;

    fn caller(agent: &str) -> Caller {
        Caller { session: "0123456789".into(), agent: agent.into(), tool: "Bash".into() }
    }

    fn run(hook: &'static str, ms: f64, starts: u32, did: Did) -> Run {
        Run { hook, ms, starts, budget: Budget { ms: 50, starts: 0 }, did }
    }

    #[test]
    fn the_table_tells_time_count_effect_and_who_drove_the_peak() {
        let dir = TempDir::new("times");
        let file = dir.path("times.jsonl");
        let times = Times::new(file.clone());
        for i in 0..10 {
            let slow = run("slow-one", 10.0 * f64::from(i + 1), 1, if i < 2 { Did::Refused } else { Did::Nothing });
            let who = caller(if i == 0 { "" } else { "a1" });
            times.add(START + i64::from(i), Event::PreToolUse, &who, &[run("quick-one", 0.5, 0, Did::Nothing), slow, run(WHOLE_EVENT, 101.0, 1, Did::Nothing)], &["90 ms: git log".to_string()], &[("handbacks", 12.3456)]);
        }
        assert!(!fs::exists(&file).unwrap(), "nothing is written per event");
        times.flush();
        let written = fs::read_to_string(&file).unwrap();
        assert!(written.lines().all(|line| line.contains(r#""programs":["90 ms: git log"]"#) && line.contains(r#""parts":{"handbacks":12.35}"#)));
        let first: Vec<bool> = written.lines().map(|line| line.contains(r#""first":true"#)).collect();
        assert!(first[0] && !first[1..].contains(&true), "only the process's first line is marked");
        fs::OpenOptions::new().append(true).open(&file).unwrap().write_all(b"{\"at\":18").unwrap();
        let text = printed(&file);
        let rows: Vec<Vec<&str>> = text.lines().skip(2).map(|line| line.split_whitespace().collect()).collect();
        assert_eq!(rows[0][..11], ["slow-one", "10", "10", "10", "20.0%", "50.00", "90.00", "100.00", "10", "10", "0.6"], "{text}");
        assert_eq!(rows[0][11..], ["01234567/a1/Bash:", "9", "of", "10", "at", "2027-01-15T08:00"], "{text}");
        assert_eq!((rows[1][0], &rows[2][..2]), ("quick-one", &["(whole", "event)"][..]), "{text}");
    }

    #[test]
    fn a_full_batch_is_written_and_a_large_file_makes_room() {
        let dir = TempDir::new("times");
        let file = dir.path("times.jsonl");
        let times = Times::new(file.clone());
        let one = || times.add(START, Event::Stop, &caller(""), &[run("flush", 1.0, 0, Did::Nothing)], &[], &[]);
        (0..BATCH).for_each(|_| one());
        assert_eq!(fs::read_to_string(&file).unwrap().lines().count(), BATCH);
        fs::OpenOptions::new().write(true).open(&file).unwrap().set_len(MOST_BYTES).unwrap();
        one();
        times.flush();
        assert_eq!(fs::read_to_string(&file).unwrap().lines().count(), 1);
        assert_eq!(fs::metadata(older(&file)).unwrap().len(), MOST_BYTES);
    }

    #[test]
    fn no_times_is_said() {
        assert_eq!(printed("/no/such/file"), "No hook has been timed yet.\n");
    }
}
