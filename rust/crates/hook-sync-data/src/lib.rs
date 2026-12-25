//! Stop (hooks/sync-data.mjs): the project's store is committed and pushed in the data repo. The work runs in
//! `kit-sync-data`, one run at a time per data repo and only when the store changed; a failure holds the next Stop.

mod git;
mod state;
pub mod worker;

use std::path::Path;
use std::time::UNIX_EPOCH;

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::detached::spawn_detached;
use kit_base::paths::central_data_root;
use kit_store::block_triage::triage_footer;
use kit_store::cache::{project_items, Query};
use kit_store::frameworks::block_once::first_sighting;
use serde_json::Value;

use crate::state::State;

pub const CHECK: &dyn Check = &SyncData;

const WORKER: &str = "kit-sync-data";
/// Names the worker's path when it does not lie beside the running program.
pub const WORKER_ENV: &str = "CLAUDE_KIT_SYNC_WORKER";
/// Store files the database holds no item for.
const LOOSE: [&str; 3] = ["SESSION.md", "config.yml", "agents.jsonl"];

/// What changes when a store file does: the items' number and newest time, and the times of the loose files. `None`
/// when the database cannot say.
fn signature(call: &Call, root: &str) -> Option<String> {
    let items = project_items(&call.env, root, Query::default()).ok()?;
    let newest = items.iter().map(|(item, _)| item.mtime_ms).fold(0.0, f64::max);
    let loose: Vec<String> = LOOSE
        .iter()
        .map(|name| {
            let changed = std::fs::metadata(Path::new(root).join(".ai").join(name)).and_then(|m| m.modified()).ok();
            changed.and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map_or(0, |at| at.as_millis()).to_string()
        })
        .collect();
    Some(format!("{} {newest} {}", items.len(), loose.join(" ")))
}

fn worker_path(call: &Call) -> Option<String> {
    if let Some(named) = call.env.non_empty(WORKER_ENV) {
        return Some(named.to_string());
    }
    let beside = std::env::current_exe().ok()?.parent()?.join(format!("{WORKER}{}", std::env::consts::EXE_SUFFIX));
    beside.exists().then(|| beside.to_string_lossy().into_owned())
}

pub struct SyncData;

impl Check for SyncData {
    fn name(&self) -> &'static str {
        "sync-data"
    }

    fn check_id(&self) -> &'static str {
        "sync-data"
    }

    fn run(&self, call: &Call) -> Verdict {
        let root = call.root();
        let Some(data) = (!root.is_empty()).then(|| central_data_root(&root, &call.env)).flatten() else {
            return Ok(Answer::pass());
        };
        let state = State::new(&root, &data, &call.env);
        let answer = match state.take() {
            Some(said) => {
                let text = said.get("text").and_then(Value::as_str).unwrap_or("").to_string();
                if said.get("refuse") == Some(&Value::Bool(true)) {
                    Answer::refuse(format!("\n{text}{}", triage_footer(&call.transcript())))
                } else {
                    Answer::pass().note(&text)
                }
            }
            None => Answer::pass(),
        };
        let now = signature(call, &root);
        if now.as_deref().is_some_and(|now| state.covers(now)) || state.held() {
            return Ok(answer);
        }
        state.starting(now.as_deref().unwrap_or(""));
        let started = match worker_path(call) {
            Some(worker) => spawn_detached(&worker, &root, &call.env).map_err(|error| format!("{WORKER} did not start: {error}")),
            None => Err(format!("{WORKER} is not beside the kit's program")),
        };
        match started {
            Err(why) if first_sighting(&format!("{root}#sync-start"), &why, &call.env) => Err(format!("{why}, so the store was not synced").into()),
            _ => Ok(answer),
        }
    }
}
