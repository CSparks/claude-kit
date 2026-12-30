use super::*;
use crate::scratch::Scratch;
use kit_base::Env;

fn env(dir: &Scratch) -> Env {
    let budget = dir.path("budget.json");
    Env::from_pairs([("CLAUDE_KIT_PHYSICAL_CORES", "16"), ("CLAUDE_KIT_BUILD_BUDGET_FILE", budget.as_str())])
}

const CONFIG: &str = "broker:\n  parallelism: { jobs: 2, test_threads: 3 }\n  repos:\n    - { name: game, path: ., main: main, remote: origin }\n    - { name: fw, path: fw, submodule: true, suite: \"npm run all\" }\n";

#[test]
fn a_config_file_is_read_and_defaults_fill_it() {
    let dir = Scratch::new("config");
    dir.write(".ai/config.yml", CONFIG);
    let cfg = read_broker_config(&dir.root(), None, &env(&dir)).expect("config");
    assert_eq!(cfg.jobs, 2.0);
    assert_eq!(cfg.test_threads, Some(3.0));
    assert_eq!(cfg.target_dir, dir.path("target"));
    assert_eq!((cfg.poll_ms, cfg.coalesce_ms, cfg.writer_cap, cfg.stall_kill_s), (2000.0, 2000.0, 3.0, None));
    assert_eq!(cfg.command_timeout, CommandTimeout { multiple: 4.0, floor_ms: 600_000.0 });
    assert!(cfg.untracked_derived);
    assert_eq!(cfg.untracked_blocks.len(), PAUSE_GLOBS.len());
    assert_eq!(cfg.repos[1].suite, ["npm run all"]);
    assert_eq!((cfg.pipeline.land_gate, cfg.pipeline.suite_schedule, cfg.pipeline.batch), ("check", "nightly", 8.0));
    assert_eq!(cfg.pipeline.nightly_at.text, "02:00");
}

#[test]
fn lanes_and_paths_follow_the_submodules() {
    let dir = Scratch::new("lanes");
    dir.write(".ai/config.yml", CONFIG);
    let cfg = read_broker_config(&dir.root(), None, &env(&dir)).expect("config");
    assert_eq!(lanes_of(&cfg), [None, Some("fw".to_string())]);
    assert_eq!(lane_of_repo(&cfg, "fw").as_deref(), Some("fw"));
    assert_eq!(lane_of_repo(&cfg, "game"), None);
    assert_eq!(broker_paths(&cfg).lock, dir.path("target/broker/broker.lock"));
    assert_eq!(broker_paths(&lane_configs(&cfg)[1]).queue, dir.path("target/broker/lanes/fw/queue"));
}

#[test]
fn the_root_lanes_lock_is_found_without_the_rest_of_the_config() {
    let dir = Scratch::new("config-lock");
    assert_eq!(root_lane_lock(&dir.root()), dir.path("target/broker/broker.lock"));
    dir.write(".ai/config.yml", "broker:\n  target_dir: build/out\n  repos:\n    - { name: x, remote: none, submodule: true }\n");
    assert!(read_broker_config(&dir.root(), None, &env(&dir)).is_err());
    assert_eq!(root_lane_lock(&dir.root()), dir.path("build/out/broker/broker.lock"));
}

#[test]
fn a_missing_file_is_an_empty_config_and_a_bad_remote_is_refused() {
    let dir = Scratch::new("config-none");
    let cfg = read_broker_config(&dir.root(), None, &env(&dir)).expect("config");
    assert!(cfg.repos.is_empty() && cfg.verify_default.is_empty());
    let bad = json!({ "repos": [{ "name": "x", "remote": "none", "submodule": true }] });
    assert!(normalize_broker(&dir.root(), &bad, &env(&dir)).is_err_and(|e| e.contains("submodule lane")));
}
