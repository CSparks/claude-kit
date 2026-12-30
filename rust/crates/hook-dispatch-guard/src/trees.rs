//! The checks that ask who else writes in the target checkout: the checkout holder, the broker daemon, the patch
//! workers and their queue.

use hook_dispatch_rules::dispatch_holder::{holder_block, register_writer, HOLDER_CHECK};
use hook_dispatch_rules::dispatch_worker::{overlap_only_blocker, worker_advice, worker_block, worker_paths, WorkerQuery, WORKER_CHECK};
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_broker::builds::dispatch_broker::{blocking_lane, broker_config};
use kit_broker::config::BrokerConfig;
use kit_shell::judges::shell_snapshot::content_hash_of;
use kit_store::checkout_holder::{holders_dir, Beat, Holders};
use kit_store::dispatch::dispatch_broker::{broker_owned_message, OwnedTree, BROKER_OWNED_CHECK};
use kit_store::dispatch::dispatch_context::tickets_cited;
use kit_store::questions::queued_dispatch::{queue_dispatch, Queued};
use kit_store::session_overlap::OverlapQuery;
use kit_store::tickets::agent_roster::Row;
use serde_json::Value;
use tree_changes::turns_of;

use crate::facts::{Facts, Report};
use crate::text::pattern;

fn holders(facts: &Facts) -> Holders {
    Holders { dir: holders_dir(&facts.call.env) }
}

pub(crate) fn holder_check(facts: &Facts, report: &mut Report) -> Option<String> {
    let session = facts.call.payload.session_id();
    if !facts.has_input || session.is_empty() || facts.parallel_asked() || !facts.writer() || facts.excluded(HOLDER_CHECK) {
        return None;
    }
    let tree = facts.target();
    let paths = worker_paths(facts.prompt, tree).unwrap_or_default();
    // Which session's kit script wrote a file is not known here (kit-script-writes.mjs has no port): the hold stands.
    let authored_by_other = |_: &str, _: &str, _: &str| false;
    let query = OverlapQuery {
        holders: &holders(facts),
        turns: &turns_of(facts.call),
        tree,
        session,
        paths: &paths,
        now_ms: facts.call.clock.now_ms,
        env: &facts.call.env,
        authored_by_other: &authored_by_other,
    };
    report.read(HOLDER_CHECK, holder_block(&query, &content_hash_of, &facts.footer(HOLDER_CHECK)))
}

/// An allowed writer dispatch makes the session the checkout's holder.
pub(crate) fn register_writer_dispatch(facts: &Facts) {
    let session = facts.call.payload.session_id();
    if !facts.has_input || session.is_empty() || !facts.writer() {
        return;
    }
    let beat = Beat { tree: facts.target(), session, label: &facts.label, origin: facts.root, now_ms: facts.call.clock.now_ms, ..Beat::default() };
    register_writer(&holders(facts), &beat, is_gate_dry_run(&facts.call.env));
}

/// Does the checkout configure a broker? Reading the settings measures the machine, so a checkout without the section
/// is left unread.
fn brokered(tree: &str) -> bool {
    let file = jspath::join(Style::native(), &[tree, ".ai", "config.yml"]);
    kit_base::local_files::read_text(&file).is_ok_and(|text| text.lines().any(|line| line.trim_start_matches(['"', '\'', '{']).starts_with("broker")))
}

pub(crate) fn broker_owned_check(facts: &Facts) -> Option<String> {
    if facts.isolated() || facts.parallel_asked() || facts.read_only() || facts.excluded(BROKER_OWNED_CHECK) {
        return None;
    }
    let tree = facts.target();
    if !brokered(tree) {
        return None;
    }
    let live = blocking_lane(facts.prompt, tree, &facts.call.env)?;
    Some(broker_owned_message(&OwnedTree {
        agent: &facts.label,
        tree,
        pid: live.held.get("pid").and_then(Value::as_i64).unwrap_or_default(),
        lane: live.lane.as_deref().unwrap_or(""),
        home: &live.home,
        footer: &facts.footer(BROKER_OWNED_CHECK),
    }))
}

/// The target checkout's broker settings and live patch workers, for a patch-worker dispatch alone.
fn workers(facts: &Facts) -> Option<(BrokerConfig, Vec<Row>)> {
    if !facts.has_input || !pattern!(r"(?i)(?:^|:)patch-worker$").is_match(facts.dispatch.agent_type()) || facts.excluded(WORKER_CHECK) {
        return None;
    }
    let config = broker_config(Some(facts.target()).filter(|tree| brokered(tree))?, &facts.call.env)?;
    let scope = |row: &Row| row.get("scope").and_then(Value::as_str).is_some_and(|s| pattern!(r"(?i)(?:^|:)patch-worker$").is_match(s));
    Some((config, facts.live().into_iter().filter(scope).collect()))
}

pub(crate) fn worker_check(facts: &Facts) -> Option<String> {
    let (config, live) = workers(facts)?;
    let query = WorkerQuery { tree: facts.target(), live: &live, cfg: Some(&config), escaped: facts.parallel_asked() };
    worker_block(&facts.dispatch, &query, &facts.footer(WORKER_CHECK))
}

pub(crate) fn worker_advice_text(facts: &Facts) -> Option<String> {
    let (config, _) = workers(facts)?;
    worker_advice(&facts.dispatch, Some(&config))
}

/// A dispatch refused only for overlapping an in-flight worker's paths waits behind it as a durable row.
pub(crate) fn queue_behind_overlap(facts: &Facts) -> Option<String> {
    let (config, live) = workers(facts)?;
    let query = WorkerQuery { tree: facts.target(), live: &live, cfg: Some(&config), escaped: facts.parallel_asked() };
    let blocker = overlap_only_blocker(&facts.dispatch, &query)?;
    let blocked_by = blocker.get("id").and_then(Value::as_str).unwrap_or("");
    let tickets = tickets_cited(facts.prompt);
    let scope = facts.input.get("subagent_type").and_then(Value::as_str).unwrap_or("");
    let row = Queued { tickets: &tickets, blocked_by, scope, brief: facts.prompt };
    let id = queue_dispatch(facts.root, &row, &facts.call.iso_now(), &facts.call.env);
    Some(format!("QUEUED {id} behind in-flight worker {blocked_by} (.ai/queued-dispatch.jsonl): the brief is held. When that worker ends, orient lists it as OPEN for the maintainer, who decides whether it runs (KIT-D132)."))
}
