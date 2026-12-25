//! Delegated work (lib/orient/agents.mjs): the in-flight roster with each agent's running build, what ended workers
//! left open, this project's shells that never exited, and the broker's lands. The roster and the builds are read now;
//! what needs a program is a background fact.

use std::process;

use hook_session_rules::handback::{reconcile_handbacks, Options};
use hook_session_rules::orphan_verify::{os_processes, verify_orphans, Verify};
use hook_session_rules::progress_store::{format_progress, progress_for, read_progress};
use hook_session_rules::successor::handoff_lines;
use hook_session_rules::Host;
use kit_background_facts::{Kind, Run};
use kit_broker::slots::collapse_repeats::{collapse_repeats, MIN_RUN};
use kit_store::questions::agent_format::{format_agent_line, status_only_agents, unlabelled_agents, LineOptions};
use kit_store::questions::orphan_shells::{excluded_id, orphan_lines, orphan_shells, project_slug, OrphanQuery, ORPHAN_AGE_MIN};
use kit_store::tickets::agent_roster::{partition_agents, read_agents, Row, AGENT_ROSTER_TAIL, AGENT_STALE_MS};
use kit_store::tickets::dispatch_ladder::{ladder_root, read_ladder};

use crate::facts::{barred, broker, lines_of, pending};
use crate::{clip, live, Ctx};

const ENDED: Kind = Kind { name: "orient-ended-work", stale_after_ms: 5 * 60_000, limit_ms: 60_000 };
const SHELLS: Kind = Kind { name: "orient-orphan-shells", stale_after_ms: 5 * 60_000, limit_ms: 60_000 };
const LEFT_WORK: &str = "OPEN work left by ended workers";
const LEFT_SHELLS: &str = "ORPHAN background shells";
const UNLABELLED_SHOWN: usize = 5;
const FINISHED_SHOWN: usize = 2;
const LINE_MAX: usize = 120;
const MS_PER_MIN: i64 = 60_000;

fn field(row: &Row, name: &str) -> String {
    row.get(name).map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string)).unwrap_or_default()
}

fn id_of(row: &Row) -> String {
    field(row, "id")
}

fn roster(ctx: &mut Ctx, rows: &[Row]) {
    let now = ctx.call.clock.now_ms;
    let live = read_progress(&ctx.root, now);
    let split = partition_agents(rows.to_vec(), now);
    if split.in_flight.is_empty() && split.finished.is_empty() && live.is_empty() {
        return;
    }
    let mut lines = Vec::new();
    // The table's aliases name the model of a row that carries only a family.
    let (env, kit_root) = (&ctx.call.env, &ctx.call.kit_root);
    let ladder = read_ladder(kit_root, ladder_root(env, kit_root), env).ok();
    let unlabelled = unlabelled_agents(rows, ladder.as_ref());
    if !unlabelled.is_empty() {
        let ids: Vec<String> = unlabelled.iter().take(UNLABELLED_SHOWN).map(|r| id_of(r)).collect();
        lines.push(format!("!! {} agent row(s) carry no model (KIT-T403): {} — shown as [model?]", unlabelled.len(), ids.join(", ")));
    }
    let status_only = status_only_agents(rows).len();
    if status_only > 0 {
        lines.push(format!("  ({status_only} status-only row(s): stops and reconciles with no dispatch recorded - not dispatches, not counted above)"));
    }
    let clip_task = |task: &str| clip(task, LINE_MAX);
    let collapse = |parts: &[&str]| collapse_repeats(parts, MIN_RUN);
    let options = LineOptions { now_ms: now, utc_offset_secs: ctx.call.clock.utc_offset_secs, clip_task: &clip_task, indent: "  ", ladder: ladder.as_ref(), collapse: &collapse };
    let mut joined = Vec::new();
    for row in &split.in_flight {
        let id = id_of(row);
        let running = progress_for(&live, &id);
        let busy = running.map_or_else(String::new, |line| format!(" — running: {}", format_progress(line, now)));
        let stale = running.is_none() && split.stale.iter().any(|s| id_of(s) == id);
        let flag = if stale {
            let reattach = if ctx.codex() { "/agents or the agent output" } else { "TaskList/output" };
            format!(" !! UNCOLLECTED (>{}m, no completion recorded — tell the maintainer; {reattach} only inside a signed bill)", AGENT_STALE_MS / MS_PER_MIN)
        } else {
            String::new()
        };
        joined.extend(running.map(|line| field(line, "key")));
        lines.push(format!("{}{busy}{flag}", format_agent_line(row, &options, &ctx.call.env)));
    }
    let from = split.finished.len().saturating_sub(FINISHED_SHOWN);
    lines.extend(split.finished[from..].iter().map(|r| format!("{} (collect output if not merged)", format_agent_line(r, &options, &ctx.call.env))));
    // A live build whose delegation has no roster row yet: the row is written when the result lands.
    for line in live.iter().filter(|line| !joined.contains(&field(line, "key"))) {
        let repo = field(line, "repo");
        let repo = if repo.is_empty() { &ctx.root } else { &repo };
        lines.push(format!("  [running]   {} — {} in {repo} (no dispatch row yet)", field(line, "key"), format_progress(line, now)));
    }
    ctx.block("--- In-flight agents (delegated work; report its state to the maintainer, reattach only inside a signed bill) ---", lines);
}

fn ended_work(run: &Run, kit_root: &str, session: &str) -> Option<Vec<String>> {
    if !barred(run, kit_root).is_empty() {
        return Some(Vec::new());
    }
    let rows = read_agents(&run.repo, AGENT_ROSTER_TAIL, None);
    let collapse = |parts: &[&str]| collapse_repeats(parts, MIN_RUN);
    let ladder = read_ladder(kit_root, ladder_root(&run.env, kit_root), &run.env).ok();
    let options = Options { host: Host { env: &run.env, kit_root }, now_ms: run.now_ms, session_id: session, auto_ack: true, collapse: &collapse, ladder: ladder.as_ref() };
    let mut lines = Vec::new();
    for item in reconcile_handbacks(&run.repo, &rows, &options).ok()? {
        let ticket = item.ticket.as_deref().unwrap_or("");
        let name = if ticket.is_empty() { item.job.as_deref().unwrap_or("") } else { ticket };
        lines.push(format!("  {name}: {}", clip(&item.text, LINE_MAX)));
        if item.kind == "successor" {
            let notes = handoff_lines(&run.env, &run.repo, ticket, &item.agent).unwrap_or_default();
            lines.extend(notes.iter().map(|line| format!("    {}", clip(line, LINE_MAX))));
        }
    }
    Some(lines)
}

fn left_shells(run: &Run) -> Option<Vec<String>> {
    let now = run.now_ms;
    let project = project_slug(&run.repo);
    let none = Default::default();
    let skip = |id: &str| excluded_id(&run.repo, id);
    let query = OrphanQuery { project: &project, session: None, ids: None, min_age_min: ORPHAN_AGE_MIN, commands: &none, now_ms: now, skip: &skip };
    let processes = || os_processes(&run.repo, &run.env);
    let verify = Verify { project: &project, processes: &processes, now_ms: now, self_pid: process::id(), env: &run.env };
    let found = verify_orphans(orphan_shells(&query, &run.env), &verify);
    Some(orphan_lines(&found).iter().map(|l| format!("  {}", l.replacen("ORPHAN SHELLS:", "ORPHAN", 1))).collect())
}

pub fn section(ctx: &mut Ctx) {
    let rows = read_agents(&ctx.root, AGENT_ROSTER_TAIL, None);
    roster(ctx, &rows);
    let (kit_root, session) = (ctx.call.kit_root.clone(), ctx.call.payload.session_id().to_string());
    match lines_of(ctx, &ENDED, &ctx.root, LEFT_WORK, move |run| ended_work(run, &kit_root, &session)) {
        None => ctx.out.push(pending(LEFT_WORK)),
        Some((lines, checked)) if !lines.is_empty() => ctx.block(
            &format!("--- OPEN, awaiting a bill of work: ended workers left work open (notice only; relay it, dispatch and reopen nothing; KIT-D132; {checked}) ---"),
            lines,
        ),
        Some(_) => {}
    }
    live::section(ctx);
    match lines_of(ctx, &SHELLS, &ctx.root, LEFT_SHELLS, left_shells) {
        None => ctx.out.push(pending(LEFT_SHELLS)),
        Some((lines, checked)) if !lines.is_empty() => {
            ctx.block(&format!("--- In-flight agents: ORPHAN background shells (stop them with TaskStop; {checked}) ---"), lines)
        }
        Some(_) => {}
    }
    if let Some((found, checked)) = broker(ctx) {
        if let Some((status, rest)) = found.status.split_first() {
            let status = if crate::budget::starts_block(status) { status.clone() } else { format!("--- {status}") };
            ctx.block(&format!("{status} ({checked})"), rest.to_vec());
        }
    }
}
