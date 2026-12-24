//! Reconciles roster rows whose agent died without a stop event (hooks/lib/agent-reconcile.mjs). Verdicts are appended
//! through the caller's `update`; a dead agent's claims and holds are released with its verdict.

use kit_base::{stat_cache, Env};
use serde_json::{Map, Value};

use crate::js::{self, pattern};
use crate::subagent_transcript::{last_entry, transcript_paths};

pub const RECONCILE_AGE_MS: i64 = 30 * 60 * 1000;
pub const TRANSCRIPT_IDLE_MS: i64 = 30 * 60 * 1000;
const WIP_MAX: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verdict {
    pub status: &'static str,
    pub reason: &'static str,
}

/// The freshest written transcript of the row decides; a row with none is left alone.
pub fn transcript_verdict(row: &Value, now_ms: i64, claude_home: &str) -> Option<Verdict> {
    let mut freshest: Option<(f64, String)> = None;
    for path in transcript_paths(row, claude_home) {
        let at = stat_cache::mtime_ms(&std::fs::metadata(&path).ok()?);
        if freshest.as_ref().is_none_or(|(best, _)| at > *best) {
            freshest = Some((at, path));
        }
    }
    let (at, path) = freshest?;
    let limit = pattern!(r"(?i)usage[ _-]?limit|rate[ _-]?limit|\b429\b|limit (?:reached|exceeded)|too many requests|resets? at");
    if limit.is_match(&last_entry(&path).ok()?) {
        return Some(Verdict { status: "killed", reason: "usage-limit" });
    }
    (now_ms as f64 - at > TRANSCRIPT_IDLE_MS as f64).then_some(Verdict { status: "stale", reason: "idle-no-completion" })
}

/// What a reconcile pass calls out to.
pub struct Reconcile<'a> {
    pub root: &'a str,
    pub now_ms: i64,
    pub utc_offset_secs: i32,
    pub claude_home: &'a str,
    /// `(root, agent id, patch)`: appends the verdict to the roster.
    pub update: &'a mut dyn FnMut(&str, &str, &Map<String, Value>),
    /// The uncommitted files of a repo.
    pub wip_of: &'a dyn Fn(&str, &Env) -> Vec<String>,
    pub release: &'a dyn Fn(&str),
    pub env: &'a Env,
}

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or("")
}

/// `rows` is the collapsed roster; returns each reconciled row with its verdict.
pub fn reconcile_agents(rows: &[Value], run: &mut Reconcile) -> Vec<Value> {
    let mut done = Vec::new();
    for row in rows {
        if text(row, "status") != "in-flight" {
            continue;
        }
        let seen = Some(text(row, "firstSeen")).filter(|s| !s.is_empty()).unwrap_or_else(|| text(row, "ts"));
        let old = js::date_parse(seen, run.utc_offset_secs).is_some_and(|at| run.now_ms - at >= RECONCILE_AGE_MS);
        if !old {
            continue;
        }
        let Some(verdict) = transcript_verdict(row, run.now_ms, run.claude_home) else {
            continue;
        };
        let target = Some(text(row, "targetRoot")).filter(|s| !s.is_empty()).unwrap_or(run.root);
        let mut wip = (run.wip_of)(target, run.env);
        wip.truncate(WIP_MAX);

        let mut patch = Map::new();
        patch.insert("status".into(), verdict.status.into());
        patch.insert("reason".into(), verdict.reason.into());
        if !wip.is_empty() {
            patch.insert("wip".into(), wip.into());
        }
        patch.insert("source".into(), "orient-reconcile".into());

        let mut written = Map::new();
        written.insert("status".into(), verdict.status.into());
        if let Some(model) = row.get("model").filter(|m| !m.is_null() && m.as_str() != Some("")) {
            written.insert("model".into(), model.clone());
        }
        written.extend(patch.clone());
        let id = text(row, "id");
        (run.update)(run.root, id, &written);
        (run.release)(id);

        let mut out = row.as_object().cloned().unwrap_or_default();
        out.extend(patch);
        done.push(Value::Object(out));
    }
    done
}
