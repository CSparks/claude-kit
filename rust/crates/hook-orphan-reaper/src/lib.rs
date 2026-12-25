//! SessionStart, Stop, SubagentStop and PostToolUse (Bash): the process reaper (hooks/orphan-reaper.mjs, KIT-T697,
//! KIT-T699). An event only looks at a stamp; when a sweep is due, once for all sessions, it runs on its own thread and
//! leaves what it ended, left alone or could not do for the next SessionStart to print. `rules` says what is ended.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicI64, Ordering};

use hook_core::{Answer, Call, Check, Event, Verdict};
use hook_session_rules::machine::{self, Link};
use hook_session_rules::process_tree::{end_all, stem, Proc};
use hook_session_rules::reap_notes;
use kit_base::Env;
use kit_store::exclusions::path_excluded;
use kit_store::questions::reap_state::{last_reap_ms, reap_stamp_path, take_report};
use kit_store::tickets::check_fault::file_tickets;
use rules::{decide, suspects, Decided, Kind};
use serde_json::{json, Value};

pub mod rules;

pub const CHECK: &dyn Check = &REAPER;

pub static REAPER: OrphanReaper = OrphanReaper { claimed: AtomicI64::new(0), start: on_a_thread };

const CHECK_ID: &str = "runaway-process";
const MS_PER_MIN: i64 = 60_000;
const START_INTERVAL_MIN: i64 = 1;
const INTERVAL_MIN: i64 = 5;

/// What one sweep needs from the call that found it due.
pub struct Sweep {
    pub env: Env,
    pub kit_root: String,
    pub cwd: String,
    pub root: String,
    pub now_ms: i64,
}

/// The machine a sweep reads and acts on.
pub struct Machine<'a> {
    pub table: &'a dyn Fn() -> Result<Vec<Proc>, String>,
    /// Asked only when a process looks left over.
    pub links: &'a dyn Fn() -> Result<Vec<Link>, String>,
    pub claude_of: &'a dyn Fn(u32) -> u32,
    pub end: &'a mut dyn FnMut(&Proc) -> Result<bool, String>,
}

pub struct OrphanReaper {
    /// When an event last looked at the stamp, so one does a minute for all sessions.
    pub claimed: AtomicI64,
    pub start: fn(Sweep),
}

fn on_a_thread(sweep: Sweep) {
    std::thread::spawn(move || {
        let links = || machine::shell_links(&sweep.cwd, &sweep.env);
        run_sweep(&sweep, &mut Machine { table: &machine::table, links: &links, claude_of: &machine::claude_of, end: &mut machine::end });
    });
}

/// What is left over on the machine. Ends nothing.
pub fn look(sweep: &Sweep, machine: &Machine) -> Result<Vec<Decided>, String> {
    let table = (machine.table)()?;
    let self_pid = std::process::id();
    let me = table.iter().find(|p| p.pid == self_pid).ok_or("the process table lacks this process")?;
    if me.started_ms > sweep.now_ms as f64 {
        return Err("the clock is behind the process table, so no age can be read".to_string());
    }
    if suspects(&table, sweep.now_ms).is_empty() {
        return Ok(Vec::new());
    }
    let mut found = decide(&table, &(machine.links)()?, machine.claude_of, sweep.now_ms, self_pid);
    found.retain(|d| !path_excluded(&sweep.root, CHECK_ID, &d.process.name));
    Ok(found)
}

/// The command line stays out: kit tickets are public.
fn ticket(found: &Decided, now_ms: i64) -> Value {
    let exe = stem(&found.process.name);
    let age_ms = now_ms as f64 - found.process.started_ms;
    let (age_min, share, reason) = ((age_ms / MS_PER_MIN as f64).floor(), found.process.cpu_ms / age_ms, found.kind.name());
    json!({
        "shape": format!("runaway-process:{reason}:{exe}"),
        "title": format!("runaway {exe} ({reason}) ended after {age_min} min"),
        "detail": format!("{exe} pid {}, {age_min} min old, cpu/age {share:.2}, reason {reason}. The command line is not recorded: kit tickets are public.", found.process.pid),
        "project": "claude-kit",
    })
}

/// Adds to `lines` as it goes, so a crash loses none of what was done before it.
fn act(sweep: &Sweep, machine: &mut Machine, lines: &mut Vec<String>) -> Result<(), String> {
    let mut tickets = Vec::new();
    for found in look(sweep, machine)? {
        let who = format!("{} {} ({})", stem(&found.process.name), found.process.pid, found.kind.words());
        let tree = match &found.tree {
            Err(why) => {
                lines.push(format!("orphan-reaper: left {who} running: {why}.{}", reap_notes::running(&found.process)));
                continue;
            }
            Ok(tree) => tree.iter().collect::<Vec<_>>(),
        };
        let (ended, failed) = end_all(&tree, machine.end);
        if ended > 0 {
            let below = if ended > 1 { format!(" and {} below it", ended - 1) } else { String::new() };
            lines.push(format!("orphan-reaper: ended {who}{below}: the Claude session that started it is gone"));
            if found.kind != Kind::Watcher {
                tickets.push(ticket(&found, sweep.now_ms));
            }
        }
        lines.extend(failed.iter().map(|why| format!("orphan-reaper: could not end {why}")));
    }
    if !tickets.is_empty() {
        file_tickets(&sweep.env, &sweep.kit_root, &sweep.cwd, &tickets);
    }
    Ok(())
}

/// One sweep: ends what is left over, and keeps a line for each process ended, left alone or not to be ended, and for a
/// sweep that failed.
pub fn run_sweep(sweep: &Sweep, machine: &mut Machine) {
    let mut lines = Vec::new();
    let done = catch_unwind(AssertUnwindSafe(|| act(sweep, machine, &mut lines))).unwrap_or_else(|_| Err("it crashed".to_string()));
    if let Err(why) = done {
        lines.push(format!("orphan-reaper: the sweep failed: {why}"));
    }
    if let Err(error) = reap_notes::keep(&lines, &sweep.env) {
        // Kit tickets are public: the error may name a folder under the user's home.
        let detail = format!("{}. {} lines were lost.", error.kind(), lines.len());
        file_tickets(&sweep.env, &sweep.kit_root, &sweep.cwd, &[json!({ "shape": "orphan-reaper:report", "title": "the orphan reaper could not keep its report", "detail": detail, "project": "claude-kit" })]);
    }
}

impl Check for OrphanReaper {
    fn name(&self) -> &'static str {
        "orphan-reaper"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let starting = call.event() == Event::SessionStart;
        let mut answer = Answer::pass();
        if starting {
            let kept = take_report(&call.env);
            for line in kept.iter().filter_map(|line| reap_notes::told(line, call.clock.now_ms, &machine::started_of)) {
                answer = answer.print(&format!("{line}\n"));
            }
        }
        let now = call.clock.now_ms;
        let claimed = self.claimed.load(Ordering::Relaxed);
        if now - claimed < MS_PER_MIN || self.claimed.compare_exchange(claimed, now, Ordering::Relaxed, Ordering::Relaxed).is_err() {
            return Ok(answer);
        }
        let stamp = reap_stamp_path(&call.env)?;
        let interval = if starting { START_INTERVAL_MIN } else { INTERVAL_MIN } * MS_PER_MIN;
        if now as f64 - last_reap_ms(&stamp, now) >= interval as f64 {
            std::fs::write(&stamp, now.to_string())?;
            let env = call.env.clone();
            (self.start)(Sweep { env, kit_root: call.kit_root.clone(), cwd: call.cwd.clone(), root: call.root(), now_ms: now });
        }
        Ok(answer)
    }
}
