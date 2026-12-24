//! The broker half of hooks/dispatch-broker.mjs: which live daemon owns a tree or a file. A lane is the root checkout
//! or one submodule repo. The paths a brief declares and the refusal text are in `kit_store::dispatch::dispatch_broker`.

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::dispatch::dispatch_broker::declared_paths;
use serde_json::Value;

use crate::build_globs::is_build_input;
use crate::config::{broker_paths, lane_configs, read_broker_config, with_lane, BrokerConfig};
use crate::lock::{hostname, pid_alive, read_lock};
use crate::slots::build_inputs::include_targets;
use crate::slots::cargo_scope::has_tracked_cargo;

/// A lane whose daemon is live. `lane` is None for the root lane, `held` the daemon's lock record.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveLane {
    pub lane: Option<String>,
    pub held: Value,
    pub home: String,
}

/// The config of a brokered tree: one that declares broker repos and tracks a Cargo workspace.
pub fn broker_config(tree: &str, env: &Env) -> Option<BrokerConfig> {
    let cfg = read_broker_config(tree, None, env).ok()?;
    (!cfg.repos.is_empty() && has_tracked_cargo(tree, env)).then_some(cfg)
}

/// The daemon holding the lane's lock. Another host's lock cannot be probed and counts as live.
fn live_lock(lane_cfg: &BrokerConfig) -> Option<Value> {
    let held = read_lock(&broker_paths(lane_cfg).lock).filter(|held| !held.is_null())?;
    if held.get("host").and_then(Value::as_str) != Some(hostname().as_str()) {
        return Some(held);
    }
    let pid = held.get("pid").and_then(Value::as_i64)?;
    pid_alive(pid).then_some(held)
}

/// The live daemon holding `tree`'s root-lane lock.
pub fn live_broker(tree: &str, env: &Env) -> Option<Value> {
    live_lock(&with_lane(&broker_config(tree, env)?, None))
}

fn found(lane_cfg: &BrokerConfig) -> Option<LiveLane> {
    let held = live_lock(lane_cfg)?;
    Some(LiveLane { lane: lane_cfg.lane.clone(), held, home: broker_paths(lane_cfg).home })
}

/// The lane of a repo-relative path, the folder of that lane's repo, and the path inside it.
fn lane_of_path(cfg: &BrokerConfig, rel: &str) -> (Option<String>, String, String) {
    let trimmed = |path: &str| {
        let slashed = jspath::slashed(path);
        slashed.strip_suffix('/').map(str::to_string).unwrap_or(slashed)
    };
    let mut subs: Vec<_> = cfg
        .repos
        .iter()
        .filter(|r| r.submodule && (rel == jspath::slashed(&r.path) || rel.starts_with(&format!("{}/", trimmed(&r.path)))))
        .collect();
    subs.sort_by_key(|r| std::cmp::Reverse(r.path.encode_utf16().count()));
    match subs.first() {
        Some(sub) => {
            let inside = rel.get(trimmed(&sub.path).len() + 1..).unwrap_or("").to_string();
            (Some(sub.name.clone()), jspath::join(Style::native(), &[&cfg.root, &sub.path]), inside)
        }
        None => (None, cfg.root.clone(), rel.to_string()),
    }
}

/// The live lane that blocks a writer dispatched into `tree`: by the build inputs among the brief's declared paths, or
/// any live lane (the root lane first) when it declares none.
pub fn blocking_lane(prompt: &str, tree: &str, env: &Env) -> Option<LiveLane> {
    let cfg = broker_config(tree, env)?;
    let Some(paths) = declared_paths(prompt, tree) else {
        return lane_configs(&cfg).iter().find_map(found);
    };
    let mut included: Vec<(String, Vec<String>)> = Vec::new();
    for rel in paths {
        let (lane, base, inside) = lane_of_path(&cfg, &rel);
        if !included.iter().any(|(known, _)| *known == base) {
            included.push((base.clone(), include_targets(&base, env)));
        }
        let targets = included.iter().find(|(known, _)| *known == base).map(|(_, targets)| targets);
        if !is_build_input(&inside) && !targets.is_some_and(|t| t.contains(&inside)) {
            continue;
        }
        if let Some(hit) = found(&with_lane(&cfg, lane.as_deref())) {
            return Some(hit);
        }
    }
    None
}

/// The live lane owning `rel` (repo-relative in `tree`), or None when no daemon holds that lane or the path is no build
/// input. The cheap checks come first: a hand edit asks this on every write.
pub fn live_lane_of_file(tree: &str, rel: &str, env: &Env) -> Option<LiveLane> {
    let cfg = read_broker_config(tree, None, env).ok()?;
    if cfg.repos.is_empty() {
        return None;
    }
    let (lane, base, inside) = lane_of_path(&cfg, &jspath::slashed(rel));
    let live = found(&with_lane(&cfg, lane.as_deref()))?;
    if !has_tracked_cargo(tree, env) {
        return None;
    }
    (is_build_input(&inside) || include_targets(&base, env).contains(&inside)).then_some(live)
}

#[cfg(test)]
#[path = "dispatch_broker_tests.rs"]
mod tests;
