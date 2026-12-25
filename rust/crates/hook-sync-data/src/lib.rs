//! Stop (hooks/sync-data.mjs): the project's store is committed and pushed in the data repo. The work runs in
//! `kit-sync-data`, one run at a time per data repo and only when something is left to sync; a failure holds the next Stop
//! and is tried again there.

mod alert;
mod git;
mod kept;
mod moving;
mod power_cut;
mod replay;
mod signature;
mod state;
#[cfg(test)]
mod move_tests;
#[cfg(test)]
mod step_tests;
mod unfinished;
mod waiting;
pub mod worker;

use hook_core::{Answer, Budget, Call, Check, Verdict};
use hook_reply_rules::stop::session;
use kit_base::detached::spawn_detached;
use kit_base::paths::{central_data_root, git_root};
use kit_store::block_triage::triage_footer;
use kit_store::cache::say_once;
use kit_store::frameworks::block_once::{clear_sighting, first_sighting};

use crate::state::{Refs, State};

pub const CHECK: &dyn Check = &SyncData;

const WORKER: &str = "kit-sync-data";
/// Names the worker's path when it does not lie beside the running program.
pub const WORKER_ENV: &str = "CLAUDE_KIT_SYNC_WORKER";
/// Sets after how many ms a step of git has taken long, for a test.
pub const LONG_ENV: &str = "CLAUDE_KIT_SYNC_LONG_MS";

fn worker_path(call: &Call) -> Option<String> {
    if let Some(named) = call.env.non_empty(WORKER_ENV) {
        return Some(named.to_string());
    }
    let beside = std::env::current_exe().ok()?.parent()?.join(format!("{WORKER}{}", std::env::consts::EXE_SUFFIX));
    beside.exists().then(|| beside.to_string_lossy().into_owned())
}

fn start_worker(call: &Call, root: &str) -> Result<(), String> {
    let worker = worker_path(call).ok_or_else(|| format!("{WORKER} is not beside the kit's program"))?;
    call.env.count_start();
    spawn_detached(&worker, root, &call.env).map_err(|error| format!("{WORKER} did not start: {error}"))
}

pub struct SyncData;

impl Check for SyncData {
    fn name(&self) -> &'static str {
        "sync-data"
    }

    fn check_id(&self) -> &'static str {
        "sync-data"
    }

    /// The worker, which nothing waits for, after a turn that changed the store. Any other Stop starts nothing.
    fn budget(&self) -> Budget {
        Budget { starts: 1, ..Budget::ORDINARY }
    }

    fn run(&self, call: &Call) -> Verdict {
        let root = git_root(call.work_dir(), &call.env.git_by_folder());
        let Some(data) = (!root.is_empty()).then(|| central_data_root(&root, &call.env)).flatten() else {
            return Ok(Answer::pass());
        };
        let state = State::new(&root, &data, &call.env);
        let mut answer = match state.take() {
            Some(said) => {
                let text = said["text"].as_str().unwrap_or("");
                if said["refuse"] == true {
                    Answer::refuse(format!("\n{text}{}", triage_footer(&call.transcript())))
                } else {
                    Answer::pass().note(text)
                }
            }
            None => Answer::pass(),
        };
        if let Some(note) = state.waiting() {
            let text = waiting::text(&note, &data, Some(call.clock.now_ms));
            // One Stop of each project is held for it.
            let is_new = first_sighting(&format!("{root}#sync-waits"), &format!("{} {}", note["pid"], note["since"]), &call.env);
            if is_new && answer.refusal.is_none() {
                answer.refusal = Some(format!("\n{text}\n{}", triage_footer(&call.transcript())));
            } else {
                answer = answer.note(&format!("{text}\n"));
            }
        }
        let wanted = match signature::of(call, &root) {
            Ok(now) if state.covers(&now, &Refs::of(&data)) => return Ok(answer),
            Ok(now) => now,
            // What changed is unknown, so the worker looks.
            Err(why) => {
                answer = answer.note(&say_once(&call.env, session(call), &why).unwrap_or_default());
                String::new()
            }
        };
        state.starting(&wanted);
        let fault = format!("{root}#sync-start");
        match start_worker(call, &root) {
            Ok(()) => clear_sighting(&fault, &call.env),
            Err(why) => {
                let why = format!("{why}, so the store was not synced");
                alert::raise(&root, &format!("[sync-data] {why}"), &call.env, call.clock.now_ms);
                if first_sighting(&fault, &why, &call.env) {
                    answer = answer.fault(self.check_id(), why);
                }
            }
        }
        Ok(answer)
    }
}
