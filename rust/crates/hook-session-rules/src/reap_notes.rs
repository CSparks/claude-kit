//! What the kit ended, left alone or could not do, kept for the next session start to print: the only place it reaches
//! someone, since a sweep runs off every event and a stopping agent reads nothing more.

use std::sync::{Mutex, PoisonError};

use kit_base::Env;
use kit_store::questions::reap_state::{take_report, write_report};

/// The newest lines are kept when no session started for long.
const KEPT: usize = 40;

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
