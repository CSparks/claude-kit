//! The roster rows of a project whose agent still runs (hooks/lib/live-roster.mjs).

use std::cell::LazyCell;

use kit_base::clock::Clock;
use kit_base::Env;
use kit_store::agent_reconcile::{reconcile_agents, Reconcile};
use kit_store::checkout_holder::{holders_dir, Holders};
use kit_store::git_state::wip_summary;
use kit_store::questions::handback_seen::resumed_and_live;
use kit_store::registry::{read_registry, registry_path};
use kit_store::subagent_transcript::{claude_home, is_live, stopped_by_harness};
use kit_store::tickets::agent_roster::{partition_agents, read_agents, update_agent, Row, AGENT_ROSTER_TAIL};
use kit_store::tickets::js_text::date_parse;
use serde_json::{Map, Value};

use crate::context::read_ladder;

/// An in-flight row older than this is treated as abandoned, unless its agent still writes.
pub const LIVE_ROW_WINDOW_MS: i64 = 2 * 60 * 60 * 1000;

/// The collapsed roster with agents that died without a stop reconciled to killed or stale, each verdict written.
pub fn read_reconciled(root: &str, clock: Clock, env: &Env, kit_root: &str) -> Vec<Row> {
    // Only a verdict written needs the table.
    let ladder = LazyCell::new(|| read_ladder(env, kit_root));
    let home = claude_home(env);
    let holders = Holders { dir: holders_dir(env) };
    let registry = read_registry(&registry_path(env));
    let mut reconcile = |rows: &[Row]| -> Vec<Row> {
        let values: Vec<Value> = rows.iter().cloned().map(Value::Object).collect();
        let mut update = |root: &str, id: &str, patch: &Map<String, Value>| update_agent(root, &Value::from(id), patch, clock.now_ms, ladder.as_ref(), env);
        let verdicts = reconcile_agents(
            &values,
            &mut Reconcile {
                root,
                now_ms: clock.now_ms,
                utc_offset_secs: clock.utc_offset_secs,
                claude_home: &home,
                registry: &registry,
                update: &mut update,
                wip_of: &|repo, env| {
                    let wip = wip_summary(repo, env);
                    wip.unread.map_or(wip.dirty, |why| vec![format!("not checked: {why}")])
                },
                release: &|id, trees| holders.release_agent_in(id, trees),
                env,
            },
        );
        rows.iter()
            .map(|row| verdicts.iter().find(|v| v.get("id") == row.get("id")).and_then(|v| v.as_object().cloned()).unwrap_or_else(|| row.clone()))
            .collect()
    };
    read_agents(root, AGENT_ROSTER_TAIL, Some(&mut reconcile))
}

/// In-flight rows young or still writing whose agent the harness did not stop, plus resumed agents still writing.
pub fn live_roster_rows(root: &str, clock: Clock, env: &Env, kit_root: &str) -> Vec<Row> {
    let parts = partition_agents(read_reconciled(root, clock, env, kit_root), clock.now_ms);
    let home = claude_home(env);
    let stopped = |row: &Row| stopped_by_harness(&Value::Object(row.clone()), &home);
    let young = |row: &Row| {
        let seen = ["firstSeen", "ts"].iter().filter_map(|k| row.get(*k)?.as_str()).find(|s| !s.is_empty()).unwrap_or("");
        date_parse(seen).is_some_and(|at| clock.now_ms - at < LIVE_ROW_WINDOW_MS)
    };
    let writing = |row: &Row| is_live(&Value::Object(row.clone()), clock.now_ms, &home);
    let mut live: Vec<Row> = parts.in_flight.into_iter().filter(|r| (young(r) || writing(r)) && !stopped(r)).collect();
    live.extend(parts.finished.into_iter().filter(|r| resumed_and_live(&Value::Object(r.clone()), clock.now_ms, env) && !stopped(r)));
    live
}
