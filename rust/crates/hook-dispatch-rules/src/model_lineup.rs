//! The capability table's freshness (scripts/model-lineup.mjs).

use std::io;

use kit_base::jspath::{self, Style};
use kit_base::time::MS_PER_DAY;
use kit_base::Env;
use kit_store::dispatch::gate_jobs::read_ladder;
use kit_store::kit_data::kit_data_text;
use kit_store::tickets::dispatch_ladder::{capability_freshness, ladder_root};
use kit_store::tickets::js_text::date_parse;
use kit_store::tickets::model_tag::Definitions;
use serde_json::Value;

use crate::js::re;

pub const LINEUP_REL: [&str; 2] = [".ai", "model-lineup.json"];

#[derive(Clone, Debug, PartialEq)]
pub struct ModelVersion {
    pub family: String,
    pub version: f64,
    pub label: String,
}

pub fn model_version(id: &str) -> Option<ModelVersion> {
    let found = re!(r"(?i)claude-([a-z]+)-(\d+)(?:-(\d+))?").captures(id)?;
    let major = &found[2];
    // A minor of more than two digits is a date, not a version.
    let minor = found.get(3).map(|m| m.as_str()).filter(|m| m.len() <= 2);
    let number = |t: &str| t.parse::<f64>().unwrap_or(0.0);
    Some(ModelVersion {
        family: found[1].to_lowercase(),
        version: number(major) + minor.map_or(0.0, |m| number(m) / 100.0),
        label: minor.map_or_else(|| major.to_string(), |m| format!("{major}.{m}")),
    })
}

fn pretty(id: &str) -> String {
    match model_version(id) {
        Some(v) => {
            let (head, rest) = v.family.split_at(1);
            format!("{}{rest} {}", head.to_uppercase(), v.label)
        }
        None => id.to_string(),
    }
}

/// The recorded lineup, when it holds a model list.
pub fn read_lineup(env: &Env, kit_root: &str) -> Option<Value> {
    let text = kit_data_text(kit_root, ladder_root(env, kit_root), &LINEUP_REL, env).ok()?;
    let data: Value = serde_json::from_str(&text).ok()?;
    data.get("models").is_some_and(Value::is_array).then_some(data)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub stale: bool,
    pub reasons: Vec<String>,
    pub age_days: Option<i64>,
    pub as_of: String,
    pub oldest_job: String,
    pub refresh_days: u64,
    pub newest_known: String,
    pub newer_than_aliases: Vec<String>,
    pub has_lineup: bool,
}

/// An error means the capability table cannot be read.
pub fn capability_status(env: &Env, kit_root: &str, now_ms: i64) -> io::Result<Status> {
    let ladder = read_ladder(&Definitions { env, kit_root })?;
    let evidence = capability_freshness(&ladder, now_ms);
    let lineup = read_lineup(env, kit_root);
    let refreshed = lineup.as_ref().and_then(|l| l.get("refreshed")).and_then(Value::as_str).unwrap_or("").to_string();
    let lineup_age = date_parse(&refreshed).map(|at| (now_ms - at).div_euclid(MS_PER_DAY));
    let models: Vec<String> =
        lineup.as_ref().and_then(|l| l.get("models")).and_then(Value::as_array).into_iter().flatten().filter_map(|m| m.as_str().map(str::to_string)).collect();
    let aliases: Vec<(String, String)> = ladder.aliases.iter().filter_map(|(f, id)| Some((f.clone(), id.as_str()?.to_string()))).collect();

    let mut newest_known = String::new();
    for id in models.iter().chain(aliases.iter().map(|(_, id)| id)) {
        let Some(v) = model_version(id) else { continue };
        if newest_known.is_empty() || model_version(&newest_known).is_some_and(|best| v.version > best.version) {
            newest_known = id.clone();
        }
    }
    let mut newer: Vec<String> = Vec::new();
    for (family, alias) in &aliases {
        let Some(have) = model_version(alias) else { continue };
        for id in &models {
            if model_version(id).is_some_and(|v| v.family == *family && v.version > have.version) && !newer.contains(id) {
                newer.push(id.clone());
            }
        }
    }

    let as_of = evidence.as_ref().map(|e| e.oldest.clone()).unwrap_or_default();
    let oldest_job = evidence.as_ref().map(|e| e.oldest_job.clone()).unwrap_or_default();
    let age_days = evidence.as_ref().map(|e| e.age_days);
    let limit = ladder.refresh_days as i64;
    let mut reasons = Vec::new();
    match age_days {
        _ if as_of.is_empty() => reasons.push("the capability table carries no evidence dates".to_string()),
        Some(age) if age > limit => reasons.push(format!("row \"{oldest_job}\" evidence {as_of} is {age} days old (period {limit})")),
        _ => {}
    }
    if let Some(age) = lineup_age.filter(|age| *age > limit) {
        reasons.push(format!("lineup refresh {refreshed} is {age} days old (period {limit})"));
    }
    for id in &newer {
        let family = model_version(id).map(|v| v.family).unwrap_or_default();
        let alias = ladder.aliases.get(&family).and_then(Value::as_str).unwrap_or("");
        reasons.push(format!("{id} is newer than the {family} alias ({alias})"));
    }
    Ok(Status {
        stale: !reasons.is_empty(),
        reasons,
        age_days,
        as_of,
        oldest_job,
        refresh_days: ladder.refresh_days,
        newest_known,
        newer_than_aliases: newer,
        has_lineup: lineup.is_some(),
    })
}

/// The one line orient prints, `!!`-prefixed when stale.
pub fn models_line(status: &Status, env: &Env, kit_root: &str) -> String {
    let as_of = if status.as_of.is_empty() { "none" } else { &status.as_of };
    let job = if status.oldest_job.is_empty() { " (".to_string() } else { format!(" ({}, ", status.oldest_job) };
    let age = status.age_days.map_or_else(|| "?".to_string(), |a| format!("{a} d"));
    let newest = if status.newest_known.is_empty() { "none".to_string() } else { pretty(&status.newest_known) };
    let body = format!("models: oldest row evidence {as_of}{job}{age}), newest known {newest}");
    if !status.stale {
        return body;
    }
    let script = |name: &str| jspath::join(Style::native(), &[ladder_root(env, kit_root), "scripts", name]);
    format!(
        "!! {body} — STALE: {}. Write research/models-capability-<date>.md (graded per-job table), run node {}, then node {} redate <date> <jobs>",
        status.reasons.join("; "),
        script("model-refresh.mjs"),
        script("job-capability.mjs")
    )
}
