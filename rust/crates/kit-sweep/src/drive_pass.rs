//! One drive's build output judged against its limits, then previewed or cleared.
//!
//! A drive within its limits loses only whole idle folders, on a run that asks for the idle rule, and compile cache unused for over
//! a day once it is filling. Past a limit, or once its free space is under the level a clearing starts at, items go in
//! [`crate::prune`]'s order. That needs the items of every folder, so while some are unread only a drive short of free space is
//! cleared.

use kit_base::iso_time::iso_string;
use kit_base::jspath;
use kit_broker::builds::drives::Drive;
use kit_broker::builds::storage_config::{limits_for, Limits, StorageConfig};
use serde_json::{json, Map, Value};

use crate::clear::Clearing;
use crate::inventory::{Item, Kind, Reason};
use crate::machine::now_ms;
use crate::plan::{Plan, Run, Taken};
use crate::prune::{choose_items, stale_caches};
use crate::stat::{entries, join};
use crate::survey::{measure, Read};

const MS_PER_MINUTE: f64 = 60_000.0;
const MS_PER_DAY: f64 = 24.0 * 60.0 * MS_PER_MINUTE;
const RETRY_EXHAUSTED_MS: f64 = 15.0 * MS_PER_MINUTE;

/// What this run may do.
pub struct Orders<'a> {
    pub cfg: &'a StorageConfig,
    pub trigger: &'a str,
    /// Whole folders go for being unused.
    pub idle: bool,
    /// Else nothing is deleted, and the report names what would go.
    pub enforcing: bool,
}

/// How a drive stands against its limits; `need` is what must be cleared to be back at the targets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    pub limits: Limits,
    pub under: bool,
    pub need: f64,
    pub filling: bool,
}

pub fn limit_state(drive: &Drive, output: f64, cfg: &StorageConfig) -> State {
    let limits = limits_for(&drive.id, drive.total, cfg);
    let under = drive.free < limits.start_free;
    let for_cap = if output > limits.cap { output - limits.cap_target } else { 0.0 };
    let for_room = if under { limits.free_target - drive.free } else { 0.0 };
    State { limits, under, need: for_cap.max(for_room), filling: output > limits.cap_target || drive.free < limits.free_target }
}

/// What one drive adds to the receipt: its report, what stays with the reason, and the counts.
pub struct Pass {
    pub report: Value,
    pub left: Vec<Value>,
    pub removed: usize,
    pub whole_dirs: usize,
    pub bytes: u64,
    pub failed: u64,
}

fn bytes_of(items: &[Item]) -> u64 {
    items.iter().map(|item| item.bytes).sum()
}

/// The folder an item is reported under.
fn place(run: &Run, item: &Item) -> String {
    jspath::slashed(item.profile.map_or(&item.name, |at| &run.survey.profiles[at].path))
}

fn reason_of(item: &Item) -> &'static str {
    item.reason.map_or("", Reason::text)
}

fn rows(run: &Run, chosen: &[Item]) -> Vec<Value> {
    struct Row<'a> {
        place: String,
        first: &'a Item,
        count: usize,
        bytes: u64,
        oldest: f64,
        newest: f64,
    }
    let mut found: Vec<Row> = Vec::new();
    for item in chosen {
        let (place, days) = (place(run, item), (run.now - item.last_use) / MS_PER_DAY);
        match found.iter_mut().find(|row| row.place == place && row.first.kind == item.kind && row.first.reason == item.reason) {
            Some(row) => {
                row.count += 1;
                row.bytes += item.bytes;
                row.oldest = row.oldest.max(days);
                row.newest = row.newest.min(days);
            }
            None => found.push(Row { place, first: item, count: 1, bytes: item.bytes, oldest: days, newest: days }),
        }
    }
    found.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    let told = |row: Row| {
        json!({
            "project": run.survey.folders[row.first.folder].project, "folder": row.place, "kind": row.first.kind.text(), "reason": reason_of(row.first),
            "count": row.count, "bytes": row.bytes, "oldestDays": row.oldest, "newestDays": row.newest,
        })
    };
    found.into_iter().map(told).collect()
}

/// A preview's line of one item. A whole folder is listed with what lies in it, so a reader sees more than its name.
fn listed(run: &Run, item: &Item) -> Value {
    let mut paths = item.paths.clone();
    if item.kind == Kind::Folder {
        paths.extend(entries(&item.name).iter().map(|entry| join(&item.name, &entry.name)));
    }
    let paths: Vec<String> = paths.iter().map(|path| jspath::slashed(path)).collect();
    let days = ((run.now - item.last_use) / MS_PER_DAY + 0.5).floor();
    json!({ "reason": reason_of(item), "kind": item.kind.text(), "days": days, "bytes": item.bytes, "paths": paths })
}

fn left_alone(run: &Run, plan: &Plan, drive: &str) -> Vec<Value> {
    let told = |at: usize| {
        let folder = &run.survey.folders[at];
        let mut line = json!({ "dir": jspath::slashed(folder.dir()), "project": folder.project, "drive": drive, "bytes": plan.output_of(at) });
        if let Some(hold) = &folder.hold {
            line["why"] = "held".into();
            line["reason"] = hold.reason.as_str().into();
            line["date"] = hold.date.as_str().into();
        } else if !folder.build.cargo {
            line["why"] = "unverified".into();
        } else if let Some(reason) = plan.found_busy(at) {
            line["why"] = "busy".into();
            line["reason"] = reason.into();
        } else {
            let (count, bytes) = plan.kept(at);
            line["why"] = "kept".into();
            line["bytes"] = bytes.into();
            line["count"] = count.into();
            return (count > 0).then_some(line);
        }
        Some(line)
    };
    plan.folders.iter().copied().filter_map(told).collect()
}

#[derive(Default)]
struct Cleared {
    items: Vec<Item>,
    partial: Vec<Item>,
    bytes: u64,
    failed: u64,
    blocked: Vec<(usize, String)>,
    cut: bool,
}

/// Each round clears what the plan holds oldest. An item that turned out to be used since stays, its folder is known afresh, and
/// the next round makes up for it; every round tries at least one item no round tried before, so the rounds end.
fn clear_drive(run: &Run, plan: &mut Plan, due: Vec<Item>, need: f64) -> Result<Cleared, String> {
    let clearing = Clearing { survey: run.survey, machine: run.machine, deadline: run.deadline };
    let mut all = Cleared::default();
    let mut taken = Taken::default();
    let next = |plan: &Plan, taken: &Taken, bytes: u64| choose_items(plan.items(taken), need - bytes as f64, run.now);
    let mut chosen = if due.is_empty() { next(plan, &taken, 0) } else { due };
    while !chosen.is_empty() && now_ms() <= run.deadline {
        let round = clearing.clear(&chosen, run.idle_since, &mut |at| plan.refresh(at))?;
        all.bytes += round.bytes;
        all.failed += round.failed;
        all.partial.extend(round.partial);
        for (folder, reason) in round.blocked {
            taken.dirs.push(run.survey.folders[folder].dir().to_string());
            match all.blocked.iter_mut().find(|(known, _)| *known == folder) {
                Some(known) => known.1 = reason,
                None => all.blocked.push((folder, reason)),
            }
        }
        chosen.iter().for_each(|item| taken.add(item));
        taken.dirs.extend(round.done.iter().filter(|item| item.kind == Kind::Folder).map(|item| item.name.clone()));
        all.items.extend(round.done);
        chosen = next(plan, &taken, all.bytes);
    }
    all.cut = !chosen.is_empty();
    Ok(all)
}

/// Judges the drive that holds `profiles`, places in the survey. An error means that a path was refused.
pub fn pass_drive(run: &Run, profiles: Vec<usize>, orders: &Orders) -> Result<Pass, String> {
    let first = &run.survey.profiles[profiles[0]];
    let drive = run.machine.drive_of(&first.path).unwrap_or_else(|| first.drive.clone());
    let mut plan = Plan::new(run, profiles);
    // Half of the time that is left, so that a clearing gets its share.
    plan.read_totals((now_ms() + run.deadline) / 2.0);
    let state = limit_state(&drive, plan.output() as f64, orders.cfg);
    let exhausted_at = run.ledger.drive(&drive.id)["exhaustedAt"].as_f64().unwrap_or(0.0);
    let exhausted = !orders.idle && state.need > 0.0 && run.now - exhausted_at < RETRY_EXHAUSTED_MS;
    let is_active = orders.idle || orders.enforcing;
    let clearing = state.need > 0.0 && !exhausted && is_active;
    let stale_due = state.filling && is_active;
    if clearing || stale_due {
        plan.read_items();
    }
    let unread = if clearing { plan.unread() } else { 0 };
    let need = if clearing && (unread == 0 || state.under) { state.need } else { 0.0 };
    let with_reason = |items: Vec<Item>, reason: Reason| items.into_iter().map(move |item| Item { reason: Some(reason), ..item });
    let whole: Vec<Item> = if orders.idle && run.idle_since > 0.0 { with_reason(plan.idle_folders(), Reason::Idle).collect() } else { Vec::new() };
    let mut gone = Taken::default();
    gone.dirs.extend(whole.iter().map(|item| item.name.clone()));
    let stale: Vec<Item> = if stale_due { with_reason(stale_caches(plan.items(&gone), run.now), Reason::Stale).collect() } else { Vec::new() };
    stale.iter().for_each(|item| gone.add(item));
    // What goes whatever the need; the need is filled from the rest.
    let due: Vec<Item> = whole.into_iter().chain(stale).collect();
    let mut projects = Map::new();
    for at in &plan.folders {
        let bytes = projects.entry(run.survey.folders[*at].project.clone()).or_insert(json!(0));
        *bytes = (bytes.as_u64().unwrap_or(0) + plan.output_of(*at)).into();
    }
    let mut report = json!({
        "id": drive.id, "total": drive.total, "free": drive.free, "cap": state.limits.cap, "floor": state.limits.floor, "need": state.need,
        "output": plan.output(), "projects": projects,
    });
    if clearing {
        report["clearable"] = bytes_of(&plan.items(&Taken::default())).into();
    }
    if exhausted {
        report["waiting"] = true.into();
    }
    for (key, count) in [("unread", unread), ("stale", plan.stale())] {
        if count > 0 {
            report[key] = count.into();
        }
    }
    let has_work = need > 0.0 || !due.is_empty();
    let cleared = if !orders.enforcing {
        let rest = need - bytes_of(&due) as f64;
        let more = if has_work { plan.confirm(|plan| choose_items(plan.items(&gone), rest, run.now)) } else { Vec::new() };
        let items: Vec<Item> = due.into_iter().chain(more).collect();
        report["items"] = items.iter().map(|item| listed(run, item)).collect();
        Cleared { items, ..Cleared::default() }
    } else if has_work {
        clear_drive(run, &mut plan, due, need)?
    } else {
        Cleared::default()
    };
    let bytes = bytes_of(&cleared.items) + bytes_of(&cleared.partial);
    report["cleared"] = bytes.into();
    if !cleared.partial.is_empty() {
        report["partial"] = rows(run, &cleared.partial).into();
    }
    report["rows"] = rows(run, &cleared.items).into();
    if cleared.cut || now_ms() > run.deadline {
        report["cut"] = true.into();
    }
    let mut left = left_alone(run, &plan, &drive.id);
    if orders.enforcing && has_work {
        settle(run, &drive, orders.trigger, need, &cleared, report["cut"] == true);
        left.extend(cleared.blocked.iter().map(|(folder, reason)| json!({ "why": "busy", "dir": jspath::slashed(run.survey.folders[*folder].dir()), "drive": drive.id, "reason": reason })));
    }
    let whole_dirs = cleared.items.iter().filter(|item| item.kind == Kind::Folder).count();
    Ok(Pass { report, left, removed: cleared.items.len(), whole_dirs, bytes, failed: cleared.failed })
}

/// Records a clearing: what each folder it took from holds now, and when the next may try.
fn settle(run: &Run, drive: &Drive, trigger: &str, need: f64, cleared: &Cleared, is_cut: bool) {
    let mut touched: Vec<usize> = Vec::new();
    for at in cleared.items.iter().chain(&cleared.partial).filter_map(|item| item.profile) {
        if !touched.contains(&at) {
            touched.push(at);
            measure(run.ledger, run.survey, at, Read::Fresh, run.now, f64::INFINITY);
        }
    }
    let short = (need - cleared.bytes as f64).max(0.0);
    // A folder a build held for a moment may give way at the next one, so only a clearing nothing stood in the way of backs off.
    let exhausted_at = (short > 0.0 && !is_cut && cleared.blocked.is_empty()).then_some(run.now);
    let last = json!({ "at": iso_string(run.now as i64), "trigger": trigger, "removed": cleared.items.len(), "bytes": cleared.bytes, "short": short });
    run.ledger.patch_drive(&drive.id, json!({ "exhaustedAt": exhausted_at, "lastClearing": last }));
}
