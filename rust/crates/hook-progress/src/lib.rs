//! PreToolUse and PostToolUse (Bash, PowerShell), SubagentStop and Stop: publishes what a session is compiling to
//! `.ai/agents-progress.jsonl` (hooks/progress.mjs, KIT-T178). Observes only. A command that is no long build leaves at
//! once, and so does a stop when the file holds no running line of its own.

use hook_core::{Answer, Call, Check, Event, Verdict};
use hook_session_rules::progress_store::{end_progress, match_long_running, progress_key, progress_path, read_progress, start_progress, sweep_progress};
use kit_base::file_memo::FileMemo;
use serde_json::Value;

pub const CHECK: &dyn Check = &Progress;

/// The keys with a running line, per progress file, read again only after it changed.
static RUNNING: FileMemo<Vec<String>> = FileMemo::new();

pub struct Progress;

fn running_keys(root: &str) -> Vec<String> {
    // At time 0 no row is stale: the sweep itself judges age.
    read_progress(root, 0).iter().filter_map(|row| row.get("key").and_then(Value::as_str).map(str::to_string)).collect()
}

impl Check for Progress {
    fn name(&self) -> &'static str {
        "progress"
    }

    fn check_id(&self) -> &'static str {
        "progress-record"
    }

    fn run(&self, call: &Call) -> Verdict {
        let sweeping = matches!(call.event(), Event::SubagentStop | Event::Stop);
        let command = call.payload.command();
        let label = if sweeping { String::new() } else { match_long_running(command) };
        if (!sweeping && label.is_empty()) || !call.adopted() {
            return Ok(Answer::pass());
        }
        let root = call.root();
        let key = progress_key(call.payload.value());
        if sweeping {
            if RUNNING.get(&progress_path(&root), || running_keys(&root)).contains(&key) {
                sweep_progress(&root, &key, call.clock.now_ms, &call.iso_now());
            }
        } else if call.event() == Event::PostToolUse {
            end_progress(&root, &key, command, &label, &call.iso_now());
        } else {
            start_progress(&root, &key, command, &label, &root, &call.iso_now());
        }
        Ok(Answer::pass())
    }
}
