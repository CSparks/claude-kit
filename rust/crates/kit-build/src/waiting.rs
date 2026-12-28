//! What a build that never started leaves behind, and the file by which a detached run knows that a build of it waits
//! (scripts/broker/queue-timeout.mjs, run-waiting.mjs). The run's clock stops while all its builds wait.

use kit_base::jspath::{self, Style};
use kit_base::Env;

const QUEUED_ENV: &str = "CLAUDE_KIT_RUN_QUEUED_FILE";
const WAITING_ENV: &str = "CLAUDE_KIT_RUN_WAITING_DIR";

/// The last line of a build that did not run. It opens with `error:`, so a filter that keeps compiler errors keeps it.
pub fn not_built(why: &str) -> String {
    format!("error: [build-budget] NOT BUILT: {why}. Any binary already there is the OLD one: do not run or measure it.")
}

pub fn gave_up(seconds: i64) -> String {
    not_built(&format!("still queued after {seconds}s, not started; run again when cores free up"))
}

fn record(env: &Env, state: &str) {
    let Some(dir) = env.non_empty(WAITING_ENV) else { return };
    // Without the file the run counts the time as running.
    let _ = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(jspath::join(Style::native(), &[dir, &std::process::id().to_string()]), state));
}

pub fn mark_waiting(env: &Env) {
    record(env, "waiting");
}

pub fn clear_waiting(env: &Env) {
    record(env, "running");
}

/// Touches the file by which a detached run knows that a build of it never started. The output line says so too.
pub fn note_give_up(env: &Env) {
    if let Some(file) = env.non_empty(QUEUED_ENV) {
        let _ = std::fs::write(file, "");
    }
}
