//! What a session start lists, in the JavaScript's order.

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use hook_core::{Answer, Call};
use hook_reply_rules::asked_page::questions_url;
use hook_reply_rules::asked_store::{asked_dir, summary_line};
use hook_reply_rules::stop::turn_store;
use hook_session_rules::process_tree::process_table;
use hook_session_rules::stuck_hooks::stuck_hooks_line;
use kit_background_facts::{Facts, Kind, Run};
use kit_broker::builds::build_tree::build_storage_lines;
use kit_broker::lock::pid_alive;
use kit_store::cache::{project_items, Query};
use kit_store::closure_scans::{is_live, scan_inbox, scan_review_queue};
use kit_store::maintenance_log::maint_log;
use kit_store::questions::runtime_publish_guard::{stop_processes_under, sweep_scratch};
use kit_store::reminders::scan_reminders;
use serde_json::json;

use crate::{command, doing, lines, read, REVIEW_DAYS};

const SWEEP: Kind = Kind { name: "publish-copies", stale_after_ms: 60_000, limit_ms: 60_000 };
/// Walks the project's folders.
const DOCS: Kind = Kind { name: "doc-review", stale_after_ms: 60_000, limit_ms: 60_000 };
/// Reads every process of the machine.
const STUCK: Kind = Kind { name: "stuck-hooks", stale_after_ms: 60_000, limit_ms: 30_000 };
/// Asks the system whether the hourly sweep is installed.
const STORAGE: Kind = Kind { name: "build-storage", stale_after_ms: 60_000, limit_ms: 30_000 };
/// Asks git once per commit of the kit.
const MODELS: Kind = Kind { name: "model-reassessment", stale_after_ms: 60_000, limit_ms: 30_000 };
/// The list a publish reads, which the kit repo alone holds.
const PUBLISHED_PROGRAMS: &str = "rust/published-programs.json";
const PROJECT_TAIL: usize = 20;
const INBOX_STALE_DAYS: i64 = 2;
const REVIEW_LIST_MAX: usize = 6;
const REMINDER_LIST_MAX: usize = 5;
const SWEPT_SHOWN: usize = 4;
const NOTES_SHOWN: usize = 5;
const NOTE_LINE_MAX: usize = 140;
const MS_PER_HOUR: f64 = 3_600_000.0;
const HOURS_PER_DAY: f64 = 24.0;

/// The untriaged captures newer than SESSION.md, newest first: how many, and a line for each of the first few.
fn active_notes(call: &Call, root: &str) -> Result<(usize, Vec<String>), String> {
    let anchor = fs::metadata(Path::new(root).join(".ai").join("SESSION.md")).ok().and_then(|m| m.modified().ok());
    let Some(anchor) = anchor.and_then(|at| at.duration_since(UNIX_EPOCH).ok()) else { return Ok((0, Vec::new())) };
    let anchor = anchor.as_secs_f64() * 1e3;
    let found = read(call, root, project_items(&call.env, root, Query { stores: &["inbox"], ..Query::default() }))?;
    let mut newer: Vec<_> = found.into_iter().filter(|(item, _)| is_live(item) && !item.file.ends_with("/README.md") && item.mtime_ms > anchor).collect();
    newer.sort_by(|a, b| b.0.mtime_ms.total_cmp(&a.0.mtime_ms));
    let shown = newer.iter().take(NOTES_SHOWN).map(|(item, path)| {
        let hours = ((call.clock.now_ms as f64 - item.mtime_ms) / MS_PER_HOUR).round().max(0.0);
        let age = if hours < HOURS_PER_DAY { format!("{hours}h") } else { format!("{}d", (hours / HOURS_PER_DAY).round()) };
        let text = fs::read_to_string(path).unwrap_or_default();
        let name = item.file.rsplit('/').next().unwrap_or("");
        let first = text.split('\n').find(|l| !l.trim().is_empty()).unwrap_or(name);
        format!("{age} ago  {}", first.trim().chars().take(NOTE_LINE_MAX).collect::<String>())
    });
    let shown = shown.collect();
    Ok((newer.len(), shown))
}

fn stuck(run: &Run) -> Option<String> {
    Some(match process_table(run.now_ms, &run.repo, &run.env) {
        Ok(table) => stuck_hooks_line(&table, run.now_ms, std::process::id()).unwrap_or_default(),
        Err(error) => format!("STUCK KIT HOOKS: not checked: {error}"),
    })
}

/// Removes the dead publish copies beside the kit's repo and says which. One that something holds takes seconds.
fn sweep(run: &Run) -> Option<String> {
    let parent = Path::new(&run.repo).parent()?.to_string_lossy();
    let swept = sweep_scratch(&parent, &|pid| pid_alive(pid as i64), &|dirs| stop_processes_under(dirs, &run.repo, &run.env));
    let named = swept[..swept.len().min(SWEPT_SHOWN)].join(", ");
    let copies = if swept.len() == 1 { "copy" } else { "copies" };
    Some(if swept.is_empty() { String::new() } else { format!("Removed {} dead publish scratch {copies} beside the repo ({named}).", swept.len()) })
}

fn closure(call: &Call, root: &str, facts: &Facts, reminders: &mut Vec<String>) -> Result<(), String> {
    let now = call.clock.now_ms;
    let inbox = read(call, root, scan_inbox(&call.env, root, INBOX_STALE_DAYS, now))?;
    if inbox.stale > 0 {
        reminders.push(format!("INBOX UN-TRIAGED: {} item(s) ≥ {INBOX_STALE_DAYS}d (oldest {}d) sitting in .ai/inbox/. Drain it (`{}`) — un-triaged capture rots silently.", inbox.stale, inbox.oldest_days, command(call, "triage")));
    }
    let (total, shown) = active_notes(call, root)?;
    if total > 0 {
        reminders.push(format!("ACTIVE WORK THE ANCHOR DOES NOT DESCRIBE: {total} untriaged capture(s) newer than SESSION.md. Read them before trusting it (`q inbox`): {}", shown.join(" | ")));
    }
    let queue = read(call, root, scan_review_queue(&call.env, root, now))?;
    if queue.count > 0 {
        let line = if queue.count <= REVIEW_LIST_MAX && !queue.ids.is_empty() {
            format!("{} in review ({})", queue.count, queue.ids.join(", "))
        } else {
            format!("{} in review, oldest {}d", queue.count, queue.oldest_days)
        };
        reminders.push(format!("REVIEW QUEUE: {line} — waiting on YOUR `{}`, not on me.", command(call, "done")));
    }
    turn_store(call).write(root, &json!({ "review": queue.count }), "");
    if let Some(line) = doing(call, root)? {
        reminders.push(format!("ZOMBIE DOING: {line} — an agent likely bailed without flipping status. Reconcile: flip to `todo` (bailed) or `review` (done): node <kit>/scripts/t.mjs status <id> todo"));
    }
    reminders.extend(facts.tell(&DOCS, [call.payload.session_id(), root], &call.env, now, lines::doc_review));
    reminders.extend(lines::agent_drift(call, root));
    // Dead publish copies lie beside the kit repo alone.
    if Path::new(root).join(PUBLISHED_PROGRAMS).exists() {
        reminders.extend(facts.tell(&SWEEP, [call.payload.session_id(), root], &call.env, now, sweep));
    }
    let due = scan_reminders(root, now).due;
    reminders.extend(due.iter().take(REMINDER_LIST_MAX).map(|r| {
        let when = if r.overdue_days > 0 { format!("{}d overdue", r.overdue_days) } else { "due today".to_string() };
        format!("REMINDER DUE: {} ({}, {when}) — done: node <kit>/scripts/rem.mjs done {}", r.title, r.id, r.id)
    }));
    if due.len() > REMINDER_LIST_MAX {
        reminders.push(format!("(+{} more reminder(s) due — rem list)", due.len() - REMINDER_LIST_MAX));
    }
    Ok(())
}

pub(crate) fn start(call: &Call, facts: &Facts) -> Answer {
    let mut answer = Answer::pass();
    let mut reminders = Vec::new();
    let (memory, maintenance) = lines::review_ages(call);
    if memory >= REVIEW_DAYS {
        reminders.push(lines::memory_due(call, memory));
    }
    let gaps = fs::read_to_string(maint_log(&call.env));
    if maintenance >= REVIEW_DAYS {
        let count = gaps.as_deref().map_or(0, |text| text.split('\n').filter(|l| !l.is_empty()).count());
        reminders.push(format!("MAINTENANCE REVIEW DUE ({maintenance}d since last review, {count} entries in maintenance-gaps.log). Before ending this session, show the user a grouped summary of gaps and ask what to act on. After review, touch {}.", lines::maintenance_stamp(call).display()));
    }
    reminders.extend(facts.tell(&MODELS, [call.payload.session_id(), &call.kit_root], &call.env, call.clock.now_ms, lines::model_reassessment));
    reminders.extend(lines::context_review(call));
    reminders.extend(lines::subagent_model(call));
    let asked = asked_dir(&call.env);
    let line = summary_line(&asked, Some(&questions_url(&asked, &call.env)));
    reminders.extend(Some(line).filter(|l| !l.is_empty()));
    let storage = |run: &Run| Some(build_storage_lines(run.now_ms, &run.repo, &run.env).join("\n"));
    reminders.extend(facts.tell(&STORAGE, [call.payload.session_id(), &call.cwd], &call.env, call.clock.now_ms, storage));
    reminders.extend(facts.tell(&STUCK, [call.payload.session_id(), ""], &call.env, call.clock.now_ms, stuck));
    if let Some(hits) = gaps.ok().map(|text| text.split('\n').filter(|l| l.contains(&call.cwd)).count()) {
        if hits > 0 {
            reminders.push(format!("Current project has {} pending gap(s) in maintenance-gaps.log. Mention early if relevant.", hits.min(PROJECT_TAIL)));
        }
    }
    if call.adopted() {
        if let Err(error) = closure(call, &call.root(), facts, &mut reminders) {
            answer = answer.fault("closure-nags", error);
        }
    }
    if reminders.is_empty() {
        return answer;
    }
    let host = if call.env.non_empty("PLUGIN_ROOT").is_some() { "Codex" } else { "Claude" };
    let listed: Vec<String> = reminders.iter().map(|r| format!("- {r}")).collect();
    answer.print(&format!("=== {host} housekeeping reminders ===\n{}\n====================================\n", listed.join("\n")))
}
