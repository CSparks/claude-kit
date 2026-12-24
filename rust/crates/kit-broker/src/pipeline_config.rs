//! The landing-gate and suite-cadence keys of the `broker:` section (scripts/broker/pipeline-config.mjs).

use kit_base::jstext;
use kit_base::Env;
use serde_json::Value;

use crate::alias::alias_of;
use crate::gate_check::gate_checks;
use crate::js_value;

const DEFAULT_CHECK: &str = "cargo check --workspace --all-targets";
const DEFAULT_SUITE: &str = "cargo test --no-fail-fast";
const LAND_GATES: [&str; 3] = ["check", "affected", "full"];
const PATCH_CHECKS: [&str; 3] = ["touched", "workspace", "off"];
const DEFAULT_TEST: &str = "cargo test";
const DEFAULT_BATCH: f64 = 8.0;
const KEEP_HOURS: f64 = 24.0;
const DEFAULT_PRECHECK_TIMEOUT_S: f64 = 90.0;
const MS_PER_S: f64 = 1000.0;
const NIGHTLY_AT: (u32, u32) = (2, 0);
const HOURS_MAX: u32 = 23;
const MINUTES_MAX: u32 = 59;

#[derive(Clone, Debug, PartialEq)]
pub struct Affected {
    pub check: String,
    pub full_check: String,
    pub test: String,
    pub match_by: &'static str,
    pub mandatory: bool,
    pub conformance: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NightlyAt {
    pub hour: u32,
    pub minute: u32,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PipelineConfig {
    pub land_gate: &'static str,
    pub patch_check: &'static str,
    pub attribute_failures: bool,
    pub recheck_deferred: bool,
    pub affected: Affected,
    pub suite_schedule: &'static str,
    pub scheduled_checks: Vec<String>,
    pub nightly_at: NightlyAt,
    pub nightly: Vec<String>,
    pub suite: Vec<String>,
    pub suite_every: f64,
    pub suite_max_landings: f64,
    pub suite_max_hours: f64,
    pub suite_partitions: f64,
    pub runner: &'static str,
    pub incremental_keep_hours: Option<f64>,
    pub batch_window_ms: f64,
    pub check_tree: bool,
    pub precheck: bool,
    pub precheck_timeout_ms: f64,
    pub batch: f64,
}

fn empty_text(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::String(s)) if s.is_empty())
}

fn given(value: Option<&Value>) -> bool {
    !js_value::nullish(value) && !empty_text(value)
}

fn positive(value: Option<&Value>, default: f64) -> f64 {
    let n = js_value::number(value);
    if n.is_finite() && given(value) && n > 0.0 { n } else { default }
}

fn one_of(value: Option<&Value>, known: [&'static str; 3]) -> Option<&'static str> {
    let text = value?.as_str()?;
    known.into_iter().find(|k| *k == text)
}

fn text_or(value: Option<&Value>, default: &str) -> String {
    match value {
        Some(v) if js_value::truthy(Some(v)) => js_value::string(v),
        _ => default.to_string(),
    }
}

/// `[].concat(value).map(String).filter(Boolean)`, nothing for an absent value.
pub(crate) fn text_list(value: Option<&Value>) -> Vec<String> {
    let items = match value {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items.iter().collect(),
        Some(other) => vec![other],
    };
    items.into_iter().map(js_value::string).filter(|s| !s.is_empty()).collect()
}

fn clock(text: &str) -> Option<(u32, u32)> {
    let (hour, minute) = text.split_once(':')?;
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    ((1..=2).contains(&hour.len()) && minute.len() == 2 && digits(hour) && digits(minute))
        .then(|| Some((hour.parse().ok()?, minute.parse().ok()?)))
        .flatten()
}

fn nightly_at(value: Option<&Value>) -> NightlyAt {
    let text = value.filter(|v| !v.is_null()).map(js_value::string);
    let (hour, minute) = text.as_deref().and_then(|t| clock(jstext::trim(t))).unwrap_or(NIGHTLY_AT);
    let (hour, minute) = (hour.min(HOURS_MAX), minute.min(MINUTES_MAX));
    NightlyAt { hour, minute, text: format!("{hour:02}:{minute:02}") }
}

/// `BROKER_LEGACY_DEFAULTS` in `env` restores the older defaults; the test fixtures set it.
pub fn pipeline_config(broker: &Value, verify_default: &[String], env: &Env, root: Option<&str>) -> Result<PipelineConfig, String> {
    let get = |key: &str| broker.get(key);
    let legacy = env.non_empty("BROKER_LEGACY_DEFAULTS").is_some();
    let a = |key: &str| get("affected").and_then(|a| a.get(key));
    let test = text_or(a("test"), DEFAULT_TEST);
    let full_check = text_or(a("check"), DEFAULT_CHECK);
    let checks = gate_checks(&full_check, &test, |prefix| match root {
        Some(root) if !root.is_empty() => alias_of(prefix, root),
        _ => Ok(None),
    })?;
    let every = js_value::number(get("suite_every"));
    let flag = |key: &str| if js_value::nullish(get(key)) { legacy } else { get(key) == Some(&Value::Bool(true)) };
    let on_unless_off = |key: &str| {
        !(get(key) == Some(&Value::Bool(false)) || (js_value::nullish(get(key)) && legacy))
    };
    let partitions = js_value::number(get("suite_partitions"));
    let batch = js_value::number(get("batch"));
    let keep = get("incremental_keep_hours");
    let window = js_value::number(get("batch_window_s"));
    let suite = match get("suite").and_then(Value::as_array) {
        Some(items) if !items.is_empty() => items.iter().map(js_value::string).collect(),
        _ if !verify_default.is_empty() => verify_default.to_vec(),
        _ => vec![DEFAULT_SUITE.to_string()],
    };
    let keep_off = matches!(keep, Some(Value::Bool(false))) || keep.and_then(Value::as_str) == Some("off");
    Ok(PipelineConfig {
        land_gate: one_of(get("land_gate"), LAND_GATES).unwrap_or(if legacy { "full" } else { "check" }),
        patch_check: one_of(get("patch_check"), PATCH_CHECKS).unwrap_or("touched"),
        attribute_failures: flag("attribute_failures"),
        recheck_deferred: flag("recheck_deferred"),
        affected: Affected {
            check: checks.gate,
            full_check,
            test,
            match_by: if a("match").and_then(Value::as_str) == Some("module") { "module" } else { "word" },
            mandatory: a("mandatory") == Some(&Value::Bool(true)),
            conformance: a("conformance").filter(|v| js_value::truthy(Some(v))).map(js_value::string),
        },
        suite_schedule: if given(get("suite_every")) || legacy { "cadence" } else { "nightly" },
        scheduled_checks: checks.scheduled,
        nightly_at: nightly_at(get("nightly_at")),
        nightly: text_list(get("nightly")),
        suite,
        suite_every: if every.is_finite() && every >= 1.0 { every.floor() } else { 1.0 },
        suite_max_landings: positive(get("suite_max_landings"), 10.0).floor(),
        suite_max_hours: positive(get("suite_max_hours"), 2.0),
        suite_partitions: if js_value::is_integer(partitions) && partitions > 1.0 { partitions } else { 1.0 },
        runner: if get("runner").and_then(Value::as_str) == Some("nextest") { "nextest" } else { "cargo" },
        incremental_keep_hours: if keep_off {
            None
        } else {
            let hours = js_value::number(keep);
            Some(if hours.is_finite() && given(keep) { hours } else { KEEP_HOURS })
        },
        batch_window_ms: if window.is_finite() && given(get("batch_window_s")) && window >= 0.0 { window * MS_PER_S } else { 0.0 },
        check_tree: on_unless_off("check_tree"),
        precheck: on_unless_off("precheck"),
        precheck_timeout_ms: positive(get("precheck_timeout_s"), DEFAULT_PRECHECK_TIMEOUT_S) * MS_PER_S,
        batch: if js_value::is_integer(batch) && batch >= 1.0 { batch } else { DEFAULT_BATCH },
    })
}
