//! What the kit ended, left alone or could not do, kept for the next session start to print: the only place it reaches
//! someone, since a sweep runs off every event and a stopping agent reads nothing more.

use std::sync::{LazyLock, Mutex, PoisonError};

use kit_base::Env;
use kit_store::questions::reap_state::{take_report, write_report};
use regex::Regex;

use crate::process_tree::Proc;

/// The newest lines are kept when no session started for long.
const KEPT: usize = 40;
const MS_PER_MIN: f64 = 60_000.0;
const MIN_PER_HOUR: i64 = 60;

static RUNNING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" \[pid ([0-9]+) since ([0-9]+)\]$").expect("a fixed pattern"));

/// Ends a line about a process that runs on: [`told`] puts its age in place of this.
pub fn running(process: &Proc) -> String {
    format!(" [pid {} since {}]", process.pid, process.started_ms)
}

/// Adds `lines` to those no session has read yet, each once.
pub fn keep(lines: &[String], env: &Env) -> std::io::Result<()> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    if lines.is_empty() {
        return Ok(());
    }
    let _held = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let mut all: Vec<String> = Vec::new();
    for line in take_report(env).into_iter().chain(lines.iter().cloned()) {
        if !line.is_empty() && !all.contains(&line) {
            all.push(line);
        }
    }
    write_report(&all[all.len().saturating_sub(KEPT)..], env)
}

/// A kept line as a session start prints it. `None` for a process that has ended since. `started_of` gives the start of
/// the process that has a pid now, 0 when the system hides it.
pub fn told(line: &str, now_ms: i64, started_of: &dyn Fn(u32) -> Option<f64>) -> Option<String> {
    let Some(found) = RUNNING.captures(line) else { return Some(line.to_string()) };
    let (Ok(pid), Ok(since)) = (found[1].parse(), found[2].parse::<f64>()) else { return Some(line.to_string()) };
    started_of(pid).filter(|start| *start == since || *start == 0.0)?;
    let minutes = ((now_ms as f64 - since) / MS_PER_MIN).floor() as i64;
    let age = if minutes < MIN_PER_HOUR { format!("{minutes} min") } else { format!("{} h {} min", minutes / MIN_PER_HOUR, minutes % MIN_PER_HOUR) };
    Some(format!("{} It has run for {age}.", &line[..found.get(0)?.start()]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_that_runs_on_is_told_with_its_age_and_one_that_ended_is_not() {
        let line = format!("left it running.{}", running(&Proc { pid: 20, started_ms: 1_798_174_801_000.0, ..Proc::default() }));
        let at = |minutes: i64, start: Option<f64>| told(&line, 1_798_174_801_000 + minutes * 60_000, &|pid| start.filter(|_| pid == 20));
        assert_eq!(at(42, Some(1_798_174_801_000.0)).as_deref(), Some("left it running. It has run for 42 min."));
        assert_eq!(at(1025, Some(1_798_174_801_000.0)).as_deref(), Some("left it running. It has run for 17 h 5 min."));
        assert!(at(1, Some(0.0)).is_some(), "a hidden start may still be it");
        assert_eq!((at(42, None), at(42, Some(1_798_174_900_000.0))), (None, None), "gone, or its pid given out again");
        assert_eq!(told("ended one", 0, &|_| None).as_deref(), Some("ended one"));
    }
}
