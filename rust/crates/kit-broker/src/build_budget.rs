//! The machine-wide Rust build budget (scripts/broker/build-budget.mjs). The core count comes from the OS and is
//! cached beside the config.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use serde_json::{json, Value};

#[cfg(not(windows))]
use crate::build_probes::{probe_output, PROBE_TIMEOUT_MS};
use crate::js_value;
use crate::lock::hostname;

pub const MIN_RESERVE_CORES: f64 = 2.0;
const DEFAULT_GAME_CORES: f64 = 6.0;
const DEFAULT_GAME_PROCESSES: [&str; 3] = ["^stiletto(-editor)?$", "^dirt-empire$", "^gridiron-blitz$"];

#[derive(Clone, Debug, PartialEq)]
pub struct BudgetConfig {
    pub reserve_cores: f64,
    pub game_cores: f64,
    pub game_processes: Vec<String>,
    /// `"scope"` or `"full"`.
    pub width: &'static str,
    /// Whether the build in front compiles the targets of the queued ones too.
    pub merge: bool,
}

/// The budget in force now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub physical: i64,
    pub reserve: i64,
    /// The budget while no game runs.
    pub full: i64,
    pub budget: i64,
    pub game: bool,
}

/// A running game takes its cores off the budget.
pub fn limits(env: &Env, cfg: &BudgetConfig, game: bool) -> Limits {
    let physical = physical_cores(env);
    let full = build_cores(physical, cfg);
    let budget = if game { (full - cfg.game_cores).max(1.0) } else { full };
    Limits { physical: physical as i64, reserve: reserve_cores(cfg) as i64, full: full as i64, budget: budget as i64, game }
}

/// A switch of the config file, for the project `cwd` lies in: `"runner": "rust"` for every project, or
/// `"runner": { "D:/dev/game": "rust" }` by project folder, the deepest folder first. Read at each call.
pub fn project_switch(file: &str, name: &str, cwd: &str) -> Option<String> {
    let raw = read_json(file)?;
    let by_folder = match raw.get(name)? {
        Value::Object(by_folder) => by_folder,
        one => return one.as_str().map(str::to_string),
    };
    let folder = |path: &str| path.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let here = format!("{}/", folder(cwd));
    let holding = by_folder.iter().filter(|(path, _)| here.starts_with(&format!("{}/", folder(path))));
    holding.max_by_key(|(path, _)| folder(path).len()).and_then(|(_, value)| value.as_str().map(str::to_string))
}

pub fn budget_config_path(env: &Env) -> String {
    match env.non_empty("CLAUDE_KIT_BUILD_BUDGET_FILE") {
        Some(file) => file.to_string(),
        None => jspath::join(Style::native(), &[&env.home_dir(), ".claude", "claude-kit-build-budget.json"]),
    }
}

fn machine_cache_path(env: &Env) -> String {
    let style = Style::native();
    jspath::join(style, &[&jspath::dirname(style, &budget_config_path(env)), "claude-kit-machine.json"])
}

fn read_json(path: &str) -> Option<Value> {
    serde_json::from_str(&String::from_utf8_lossy(&std::fs::read(path).ok()?)).ok()
}

fn count(value: Option<&Value>, fallback: f64) -> f64 {
    match value.and_then(Value::as_f64) {
        Some(x) if js_value::is_integer(x) && x >= 0.0 => x,
        _ => fallback,
    }
}

pub fn read_budget_config(file: &str) -> BudgetConfig {
    let raw = read_json(file).unwrap_or_else(|| json!({}));
    BudgetConfig {
        reserve_cores: count(raw.get("reserveCores"), MIN_RESERVE_CORES),
        game_cores: count(raw.get("gameCores"), DEFAULT_GAME_CORES),
        game_processes: match raw.get("gameProcesses").and_then(Value::as_array) {
            Some(names) => names.iter().map(js_value::string).collect(),
            None => DEFAULT_GAME_PROCESSES.iter().map(|name| name.to_string()).collect(),
        },
        width: if raw.get("width").and_then(Value::as_str) == Some("full") { "full" } else { "scope" },
        merge: raw.get("merge").and_then(Value::as_str) != Some("off"),
    }
}

#[cfg(not(windows))]
/// `parseInt(text, 10)`: the leading digits after white space and a sign.
fn parse_int(text: &str) -> Option<f64> {
    let text = text.trim_start_matches(kit_base::jstext::is_space);
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    rest[..end].parse::<f64>().ok().map(|n| sign * n)
}

/// Read through a system call, one record per core.
#[cfg(windows)]
fn detect_physical_cores(_env: &Env) -> Option<f64> {
    use windows_sys::Win32::System::SystemInformation::{GetLogicalProcessorInformationEx, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX};
    let mut bytes = 0u32;
    // SAFETY: the first call only gives the size; the second fills a buffer of that size, aligned for the records, and
    // each record read starts inside what it filled.
    unsafe {
        GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut bytes);
        let mut buffer = vec![0u64; (bytes as usize).div_ceil(size_of::<u64>())];
        let records = buffer.as_mut_ptr().cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
        if GetLogicalProcessorInformationEx(RelationProcessorCore, records, &mut bytes) == 0 {
            return None;
        }
        let (mut at, mut cores) = (0, 0.0);
        while at < bytes as usize {
            at += (&raw const (*records.byte_add(at)).Size).read() as usize;
            cores += 1.0;
        }
        Some(cores)
    }
}

#[cfg(not(windows))]
fn detect_physical_cores(env: &Env) -> Option<f64> {
    if cfg!(target_os = "macos") {
        return parse_int(&probe_output("sysctl", &["-n", "hw.physicalcpu"], PROBE_TIMEOUT_MS, env)?);
    }
    let out = probe_output("lscpu", &["-p=CORE,SOCKET"], PROBE_TIMEOUT_MS, env)?;
    let cores: std::collections::HashSet<&str> = out.split('\n').filter(|line| !line.is_empty() && !line.starts_with('#')).collect();
    Some(cores.len() as f64)
}

/// The OS physical core count; `CLAUDE_KIT_PHYSICAL_CORES` overrides. A probe result is written to the cache file.
pub fn physical_cores(env: &Env) -> f64 {
    let forced = env.get("CLAUDE_KIT_PHYSICAL_CORES").map_or(f64::NAN, js_value::text_number);
    if js_value::is_integer(forced) && forced > 0.0 {
        return forced;
    }
    let cache = machine_cache_path(env);
    let host = hostname();
    if let Some(record) = read_json(&cache) {
        if record.get("host").and_then(Value::as_str) == Some(host.as_str()) {
            let cached = record.get("physicalCores").and_then(Value::as_f64);
            if let Some(cores) = cached.filter(|&c| js_value::is_integer(c) && c > 0.0) {
                return cores;
            }
        }
    }
    let Some(found) = detect_physical_cores(env).filter(|&c| c > 0.0) else {
        return std::thread::available_parallelism().map_or(1.0, |n| n.get() as f64);
    };
    if let Some(parent) = Path::new(&cache).parent() {
        let record = json!({ "host": host, "physicalCores": found as i64 });
        // An unwritable cache only costs a re-detect.
        let _ = std::fs::create_dir_all(parent).and_then(|()| std::fs::write(&cache, record.to_string()));
    }
    found
}

pub fn reserve_cores(cfg: &BudgetConfig) -> f64 {
    MIN_RESERVE_CORES.max(cfg.reserve_cores)
}

/// The budget in cores, at least 1.
pub fn build_cores(physical: f64, cfg: &BudgetConfig) -> f64 {
    (physical - reserve_cores(cfg)).max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    #[test]
    fn a_missing_config_is_the_defaults_and_bad_values_fall_back() {
        let dir = Scratch::new("budget");
        let missing = read_budget_config(&dir.path("none.json"));
        assert_eq!((missing.reserve_cores, missing.game_cores, missing.width), (2.0, 6.0, "scope"));
        assert_eq!(missing.game_processes.len(), DEFAULT_GAME_PROCESSES.len());
        let file = dir.write("b.json", r#"{"reserveCores":1.5,"gameCores":-1,"gameProcesses":["a",2],"width":"full"}"#);
        let cfg = read_budget_config(&file);
        assert_eq!((cfg.reserve_cores, cfg.game_cores, cfg.width), (2.0, 6.0, "full"));
        assert_eq!(cfg.game_processes, ["a", "2"]);
    }

    #[test]
    fn the_reserve_is_never_below_the_minimum() {
        let dir = Scratch::new("reserve");
        let cfg = read_budget_config(&dir.write("b.json", r#"{"reserveCores":0}"#));
        assert_eq!(reserve_cores(&cfg), 2.0);
        assert_eq!(build_cores(16.0, &cfg), 14.0);
        assert_eq!(build_cores(2.0, &cfg), 1.0);
    }

    #[test]
    fn a_switch_is_read_for_the_deepest_folder_named() {
        let dir = Scratch::new("switch");
        let by_folder = dir.write("b.json", r#"{"runner":{"D:/dev/Game":"rust","D:\\dev\\game\\old\\":"node"}}"#);
        let read = |cwd: &str| project_switch(&by_folder, "runner", cwd);
        assert_eq!(read("d:\\dev\\game").as_deref(), Some("rust"));
        assert_eq!(read("D:/dev/game/crates/x").as_deref(), Some("rust"));
        assert_eq!(read("D:/dev/game/old/x").as_deref(), Some("node"));
        assert_eq!(read("D:/dev/game2"), None);
        assert_eq!(project_switch(&by_folder, "round", "D:/dev/game"), None);
        assert_eq!(project_switch(&dir.write("c.json", r#"{"round":"off"}"#), "round", "D:/x").as_deref(), Some("off"));
    }

    #[test]
    fn a_game_takes_its_cores_off_the_budget() {
        let env = Env::from_pairs([("CLAUDE_KIT_PHYSICAL_CORES", "16")]);
        let cfg = read_budget_config("");
        assert_eq!(limits(&env, &cfg, false), Limits { physical: 16, reserve: 2, full: 14, budget: 14, game: false });
        assert_eq!(limits(&env, &cfg, true).budget, 8);
    }

    #[test]
    fn cores_come_from_the_override_then_the_cache() {
        let dir = Scratch::new("cores");
        let file = dir.path("b.json");
        let mut env = Env::from_pairs([("CLAUDE_KIT_BUILD_BUDGET_FILE", file.as_str()), ("CLAUDE_KIT_PHYSICAL_CORES", "24")]);
        assert_eq!(physical_cores(&env), 24.0);
        env.remove("CLAUDE_KIT_PHYSICAL_CORES");
        dir.write("claude-kit-machine.json", &json!({ "host": hostname(), "physicalCores": 7 }).to_string());
        assert_eq!(physical_cores(&env), 7.0);
    }

    #[cfg(windows)]
    #[test]
    fn the_system_call_counts_the_cores_windows_reports() {
        let env = Env::from_process();
        let query = "(Get-CimInstance Win32_Processor | Measure-Object NumberOfCores -Sum).Sum";
        let reported = kit_base::exec::run("powershell", &["-NoProfile", "-Command", query], ".", &env);
        assert_eq!(detect_physical_cores(&env), reported.trim().parse().ok(), "{reported}");
    }
}
