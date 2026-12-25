//! The work a session still has running or queued, across every checkout one writer's records can fall under
//! (hooks/lib/live-work.mjs): roster agents, running or waiting builds and queued broker jobs.

use std::fs;
use std::path::Path;

use hook_core::Call;
use hook_dispatch_rules::live_roster::live_roster_rows;
use kit_base::jspath::{self, Style};
use kit_base::jsjson;
use kit_broker::slots::build_slot_dir::{queue_dir, slot_dir};
use kit_broker::slots::build_slot_store::{alive, read_rec, SLOT_PREFIX};
use kit_store::frameworks::check_roots::check_trees;
use serde_json::Value;

fn norm(path: &str) -> String {
    let real = jspath::realpath(path).unwrap_or_else(|| path.to_string());
    real.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

fn within(dir: &str, tree: &str) -> bool {
    let (dir, tree) = (norm(dir), norm(tree));
    !dir.is_empty() && (dir == tree || dir.strip_prefix(&tree).is_some_and(|rest| rest.starts_with('/')))
}

fn names(dir: &str) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect()
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn live_build(call: &Call, trees: &[String]) -> bool {
    let dir = slot_dir(&call.env);
    let queue = queue_dir(&dir);
    let waiting = names(&queue).into_iter().map(|name| join(&[&queue, &name]));
    let running = names(&dir).into_iter().filter(|name| name.starts_with(SLOT_PREFIX)).map(|name| join(&[&dir, &name]));
    waiting.chain(running).filter_map(|path| read_rec(&path)).any(|rec| {
        let cwd = rec.get("cwd").and_then(Value::as_str).unwrap_or("");
        alive(Some(&rec)) && trees.iter().any(|tree| within(cwd, tree))
    })
}

fn queued_job(tree: &str) -> bool {
    let queue = join(&[tree, "target", "broker", "queue"]);
    let results = join(&[tree, "target", "broker", "results"]);
    names(&queue).into_iter().filter(|file| file.ends_with(".json") && !Path::new(&join(&[&results, file])).exists()).any(|file| {
        let job = fs::read(join(&[&queue, &file])).ok().and_then(|bytes| jsjson::parse(&String::from_utf8_lossy(&bytes)).ok());
        // A measurement job never counts.
        job.is_some_and(|job| !matches!(job.get("measure"), Some(Value::Bool(true))) && !job.is_null())
    })
}

pub fn has_live_work(call: &Call) -> bool {
    let trees = check_trees(&call.root(), &call.env);
    trees.iter().any(|tree| !live_roster_rows(tree, call.clock, &call.env, &call.kit_root).is_empty())
        || live_build(call, &trees)
        || trees.iter().any(|tree| queued_job(tree))
}
