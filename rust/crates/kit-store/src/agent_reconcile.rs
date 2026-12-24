//! Reconciles roster rows whose agent died without a stop event (hooks/lib/agent-reconcile.mjs). Verdicts are appended
//! through the caller's `update`; a dead agent's claims and holds in this project are released with its verdict.

use kit_base::jspath::{self, Style};
use kit_base::{stat_cache, Env};
use serde_json::{Map, Value};

use crate::framework_store::is_submodule_checkout;
use crate::js;
use crate::registry::Registry;
use crate::subagent_transcript::{is_id, last_entry, transcript_paths, ClaudeDirs};

pub const RECONCILE_AGE_MS: i64 = 30 * 60 * 1000;
pub const TRANSCRIPT_IDLE_MS: i64 = 30 * 60 * 1000;
const WIP_MAX: usize = 12;
const TOO_MANY_REQUESTS: u64 = 429;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verdict {
    pub status: &'static str,
    pub reason: &'static str,
}

/// Is the transcript entry the harness's own notice that the agent hit a usage limit. Only the entry's marks count: the
/// same words in a tool result or a file the agent read are not a notice.
fn is_limit_notice(line: &str) -> bool {
    serde_json::from_str::<Value>(line).is_ok_and(|entry| {
        entry.get("isApiErrorMessage").and_then(Value::as_bool) == Some(true)
            && (text(&entry, "error") == "rate_limit" || entry.get("apiErrorStatus").and_then(Value::as_u64) == Some(TOO_MANY_REQUESTS))
    })
}

/// The freshest written transcript of the row decides; a row with none is left alone.
pub fn transcript_verdict(row: &Value, now_ms: i64, dirs: &ClaudeDirs) -> Option<Verdict> {
    let mut freshest: Option<(f64, String)> = None;
    for path in transcript_paths(row, dirs) {
        let at = stat_cache::mtime_ms(&std::fs::metadata(&path).ok()?);
        if freshest.as_ref().is_none_or(|(best, _)| at > *best) {
            freshest = Some((at, path));
        }
    }
    let (at, path) = freshest?;
    if is_limit_notice(&last_entry(&path).ok()?) {
        return Some(Verdict { status: "killed", reason: "usage-limit" });
    }
    (now_ms as f64 - at > TRANSCRIPT_IDLE_MS as f64).then_some(Verdict { status: "stale", reason: "idle-no-completion" })
}

/// What a reconcile pass calls out to.
pub struct Reconcile<'a> {
    pub root: &'a str,
    pub now_ms: i64,
    pub utc_offset_secs: i32,
    pub claude_home: &'a ClaudeDirs,
    /// The machine's checkouts: the only other places a row can send git to.
    pub registry: &'a Registry,
    /// `(root, agent id, patch)`: appends the verdict to the roster.
    pub update: &'a mut dyn FnMut(&str, &str, &Map<String, Value>),
    /// The uncommitted files of a repo.
    pub wip_of: &'a dyn Fn(&str, &Env) -> Vec<String>,
    /// `(agent id, trees)`: releases the agent's holds and claims on those checkouts.
    pub release: &'a dyn Fn(&str, &[String]),
    pub env: &'a Env,
}

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or("")
}

const NOT_LOOKED_AT: &str = "not checked: the row's targetRoot is no checkout on this machine";

fn same_dir(a: &str, b: &str) -> bool {
    a == b || jspath::realpath(a).is_some_and(|x| jspath::realpath(b).is_some_and(|y| x.eq_ignore_ascii_case(&y)))
}

/// Is `target` this root, a registered checkout, or a submodule checkout inside one of those.
fn known_checkout(target: &str, root: &str, registry: &Registry) -> bool {
    if jspath::slashed(target).starts_with("//") || !jspath::is_absolute(Style::native(), target) {
        return false;
    }
    let owners = || std::iter::once(root).chain(registry.projects.values().filter_map(Value::as_str));
    let collapsed = jspath::resolve(Style::native(), target, &[]);
    let inside = |owner: &str| {
        let owner = jspath::slashed(&jspath::resolve(Style::native(), owner, &[])).to_lowercase();
        jspath::slashed(&collapsed).to_lowercase().starts_with(&format!("{}/", owner.trim_end_matches('/')))
    };
    owners().any(|owner| same_dir(&collapsed, owner)) || (is_submodule_checkout(&collapsed) && owners().any(inside))
}

/// `rows` is the collapsed roster; returns each reconciled row with its verdict.
pub fn reconcile_agents(rows: &[Value], run: &mut Reconcile) -> Vec<Value> {
    let mut done = Vec::new();
    for row in rows {
        if text(row, "status") != "in-flight" || !is_id(text(row, "id")) {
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
        let known = known_checkout(target, run.root, run.registry);
        // No list reads as a clean tree, so a tree that was not looked at says so.
        let mut wip = if known { (run.wip_of)(target, run.env) } else { vec![NOT_LOOKED_AT.to_string()] };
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
        let mut trees = vec![run.root.to_string()];
        if known && target != run.root {
            trees.push(target.to_string());
        }
        (run.release)(id, &trees);

        let mut out = row.as_object().cloned().unwrap_or_default();
        out.extend(patch);
        done.push(Value::Object(out));
    }
    done
}
