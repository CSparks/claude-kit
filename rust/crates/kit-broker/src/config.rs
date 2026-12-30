//! The broker's per-project configuration from `.ai/config.yml` (scripts/broker/config.mjs).

use kit_base::jspath::{self, Style};
use kit_base::Env;
use serde_json::{json, Value};

use crate::build_budget::{budget_config_path, build_cores, physical_cores, read_budget_config};
use crate::build_globs::PAUSE_GLOBS;
use crate::config_yaml::parse_yaml;
use crate::jobs::{resolve_jobs, total_mem_bytes, Machine};
use crate::js_value;
use crate::no_remote::no_remote_refusal;
use crate::pipeline_config::{pipeline_config, text_list, PipelineConfig};

const MS_PER_S: f64 = 1000.0;
const DEFAULT_TIMEOUT_MULTIPLE: f64 = 4.0;
const DEFAULT_TIMEOUT_FLOOR_S: f64 = 600.0;
const DEFAULT_POLL_MS: f64 = 2000.0;
const DEFAULT_COALESCE_MS: f64 = 2000.0;
const DEFAULT_WRITER_CAP: f64 = 3.0;
const DEFAULT_VERIFY: &str = "cargo test --no-fail-fast";

#[derive(Clone, Debug, PartialEq)]
pub struct Repo {
    pub name: String,
    pub path: String,
    pub main: String,
    pub remote: String,
    pub submodule: bool,
    pub pin_in: String,
    pub pre_push: bool,
    pub auto_pin: bool,
    pub gate_prebuild: Option<String>,
    pub suite: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CommandTimeout {
    pub multiple: f64,
    pub floor_ms: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BrokerConfig {
    pub root: String,
    pub target_dir: String,
    pub jobs: f64,
    pub test_threads: Option<f64>,
    pub verify_default: Vec<String>,
    pub poll_ms: f64,
    pub coalesce_ms: f64,
    pub stall_kill_s: Option<f64>,
    pub writer_cap: f64,
    pub command_timeout: CommandTimeout,
    pub untracked_blocks: Vec<String>,
    pub untracked_derived: bool,
    pub dirty_blocks: Vec<String>,
    pub repos: Vec<Repo>,
    /// `None` is the root lane.
    pub lane: Option<String>,
    pub pipeline: PipelineConfig,
}

fn native_join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The config of `root`; `ai_dir` defaults to `<root>/.ai`. A missing file is the defaults.
pub fn read_broker_config(root: &str, ai_dir: Option<&str>, env: &Env) -> Result<BrokerConfig, String> {
    let file = match ai_dir {
        Some(dir) => native_join(&[dir, "config.yml"]),
        None => native_join(&[root, ".ai", "config.yml"]),
    };
    let text = std::fs::read(file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let doc = parse_yaml(&text);
    let empty = json!({});
    let broker = doc.get("broker").filter(|b| js_value::truthy(Some(b))).unwrap_or(&empty);
    normalize_broker(root, broker, env)
}

fn target_dir_of(root: &str, broker: &Value) -> String {
    let style = Style::native();
    let named = text_or(broker.get("target_dir"), &native_join(&[root, "target"]));
    if jspath::is_absolute(style, &named) { named } else { jspath::resolve(style, root, &[&named]) }
}

fn lock_in(home: &str) -> String {
    native_join(&[home, "broker.lock"])
}

/// The lock of the root lane of the checkout at `root`, read without probing the machine; a config the broker refuses has one.
pub fn root_lane_lock(root: &str) -> String {
    let text = std::fs::read(native_join(&[root, ".ai", "config.yml"])).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let target = target_dir_of(root, parse_yaml(&text).get("broker").unwrap_or(&Value::Null));
    lock_in(&native_join(&[&target, "broker"]))
}

fn text_or(value: Option<&Value>, default: &str) -> String {
    match value {
        Some(v) if js_value::truthy(Some(v)) => js_value::string(v),
        _ => default.to_string(),
    }
}

fn text_unless_nullish(value: Option<&Value>, default: &str) -> String {
    value.filter(|v| !v.is_null()).map_or_else(|| default.to_string(), js_value::string)
}

fn strings(value: Option<&Value>) -> Option<Vec<String>> {
    Some(value?.as_array()?.iter().map(js_value::string).collect())
}

fn num(value: Option<&Value>, default: f64) -> f64 {
    let n = js_value::number(value);
    if n.is_finite() { n } else { default }
}

fn normalize_repo(entry: &Value) -> Result<Repo, String> {
    let get = |key: &str| entry.get(key);
    let repo = Repo {
        name: text_or(get("name"), ""),
        path: text_unless_nullish(get("path"), "."),
        main: text_or(get("main"), "main"),
        remote: text_or(get("remote"), "origin"),
        submodule: js_value::truthy(get("submodule")),
        pin_in: text_unless_nullish(get("pin_in"), "."),
        pre_push: js_value::truthy(get("pre_push")),
        auto_pin: js_value::truthy(get("auto_pin")),
        gate_prebuild: get("gate_prebuild").filter(|v| js_value::truthy(Some(v))).map(js_value::string),
        suite: text_list(get("suite")),
    };
    match no_remote_refusal(&repo.name, &repo.remote, repo.submodule, repo.pre_push) {
        Some(refusal) => Err(refusal),
        None => Ok(repo),
    }
}

/// The budget's cores and the memory, probed as the JavaScript probes them on every read.
fn machine(env: &Env) -> Machine {
    let cores = build_cores(physical_cores(env), &read_budget_config(&budget_config_path(env)));
    Machine { cores, mem_bytes: total_mem_bytes() }
}

/// The `broker:` section `broker` of the checkout at `root`, defaults filled in. `Err` is a config the broker refuses.
pub fn normalize_broker(root: &str, broker: &Value, env: &Env) -> Result<BrokerConfig, String> {
    let get = |key: &str| broker.get(key);
    let target_dir = target_dir_of(root, broker);
    let parallelism = |key: &str| get("parallelism").and_then(|p| p.get(key));
    let jobs = resolve_jobs(parallelism("jobs"), machine(env));
    let threads = js_value::number(parallelism("test_threads"));
    let verify_default = match strings(get("verify_default")) {
        Some(list) if !list.is_empty() => list,
        _ if env.non_empty("BROKER_LEGACY_DEFAULTS").is_some() => vec![DEFAULT_VERIFY.to_string()],
        _ => Vec::new(),
    };
    let repos = get("repos").and_then(Value::as_array).map_or(Ok(Vec::new()), |list| list.iter().map(normalize_repo).collect::<Result<Vec<_>, _>>())?;
    let stall = get("stall_kill_s");
    let stall_kill_s = if js_value::nullish(stall) || stall.and_then(Value::as_str) == Some("") {
        None
    } else {
        Some(js_value::number(stall)).filter(|n| n.is_finite())
    };
    let default_blocks = || PAUSE_GLOBS.map(String::from).to_vec();
    let untracked = strings(get("untracked_blocks"));
    let pipeline = pipeline_config(broker, &verify_default, env, Some(root))?;
    Ok(BrokerConfig {
        root: root.to_string(),
        target_dir,
        jobs,
        test_threads: Some(threads).filter(|&t| js_value::is_integer(t) && t >= 1.0),
        poll_ms: num(get("poll_ms"), DEFAULT_POLL_MS),
        coalesce_ms: num(get("coalesce_ms"), DEFAULT_COALESCE_MS).max(0.0),
        stall_kill_s,
        writer_cap: num(get("writer_cap"), DEFAULT_WRITER_CAP).floor().max(1.0),
        command_timeout: CommandTimeout {
            multiple: num(get("command_timeout_multiple"), DEFAULT_TIMEOUT_MULTIPLE).max(1.0),
            floor_ms: num(get("command_timeout_floor_s"), DEFAULT_TIMEOUT_FLOOR_S).max(0.0) * MS_PER_S,
        },
        untracked_derived: untracked.is_none(),
        untracked_blocks: untracked.unwrap_or_else(default_blocks),
        dirty_blocks: strings(get("dirty_blocks")).unwrap_or_else(default_blocks),
        verify_default,
        repos,
        lane: None,
        pipeline,
    })
}

pub fn repo_by_name<'a>(cfg: &'a BrokerConfig, name: &str) -> Option<&'a Repo> {
    cfg.repos.iter().find(|r| r.name == name)
}

/// The lane serving a repo: its own name for a submodule, else the root lane.
pub fn lane_of_repo(cfg: &BrokerConfig, repo_name: &str) -> Option<String> {
    repo_by_name(cfg, repo_name).filter(|r| r.submodule).map(|r| r.name.clone())
}

pub fn with_lane(cfg: &BrokerConfig, lane: Option<&str>) -> BrokerConfig {
    BrokerConfig { lane: lane.filter(|l| !l.is_empty()).map(str::to_string), ..cfg.clone() }
}

/// The root lane, then every submodule repo's.
pub fn lanes_of(cfg: &BrokerConfig) -> Vec<Option<String>> {
    std::iter::once(None).chain(cfg.repos.iter().filter(|r| r.submodule).map(|r| Some(r.name.clone()))).collect()
}

/// The per-lane configs of a checkout, root lane first.
pub fn lane_configs(cfg: &BrokerConfig) -> Vec<BrokerConfig> {
    lanes_of(cfg).iter().map(|lane| with_lane(cfg, lane.as_deref())).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokerPaths {
    pub home: String,
    pub queue: String,
    pub results: String,
    pub logs: String,
    pub lock: String,
    pub beat: String,
    pub spawning: String,
}

/// The control folders of a lane under `<target_dir>/broker`.
pub fn broker_paths(cfg: &BrokerConfig) -> BrokerPaths {
    let home = match &cfg.lane {
        Some(lane) => native_join(&[&cfg.target_dir, "broker", "lanes", lane]),
        None => native_join(&[&cfg.target_dir, "broker"]),
    };
    let under = |name: &str| native_join(&[&home, name]);
    BrokerPaths {
        queue: under("queue"),
        results: under("results"),
        logs: under("logs"),
        lock: lock_in(&home),
        beat: under("broker.beat"),
        spawning: under("broker.spawning"),
        home,
    }
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
