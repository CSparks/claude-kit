//! SessionStart, Stop, SubagentStop and PostToolUse (Bash): the process reaper (hooks/orphan-reaper.mjs, KIT-T697,
//! KIT-T699). An event only looks at a stamp; when a reap is due, once for all sessions, it runs on its own thread and
//! leaves its lines for the next SessionStart. It never ends this service, a claude process, or a process whose start
//! time is not the one it read.

use std::sync::atomic::{AtomicI64, Ordering};

use hook_core::{Answer, Call, Check, Event, Verdict};
use hook_session_rules::process_tree::{is_claude, kill_tree, Proc};
use kit_base::runner::{run_program, Program};
use kit_base::Env;
use kit_store::exclusions::path_excluded;
use kit_store::questions::reap_state::{last_reap_ms, reap_stamp_path, take_report, write_report};
use kit_store::tickets::check_fault::file_tickets;
use serde_json::json;

pub mod rules;
pub mod system;

pub const CHECK: &dyn Check = &REAPER;

pub static REAPER: OrphanReaper = OrphanReaper { claimed: AtomicI64::new(0), start: on_a_thread };

const CHECK_ID: &str = "runaway-process";
const MS_PER_MIN: i64 = 60_000;
const START_INTERVAL_MIN: i64 = 1;
const INTERVAL_MIN: i64 = 5;
const LISTING_LIMIT_MS: u64 = 60_000;

/// What one reap needs from the call that found it due.
pub struct Sweep {
    pub env: Env,
    pub kit_root: String,
    pub cwd: String,
    pub root: String,
    pub now_ms: i64,
}

pub struct OrphanReaper {
    /// When an event last looked at the stamp, so one does a minute for all sessions.
    pub claimed: AtomicI64,
    pub start: fn(Sweep),
}

fn on_a_thread(sweep: Sweep) {
    std::thread::spawn(move || run_sweep(&sweep, &system::table(), &mut |p| system::end(p)));
}

/// Git Bash's listing with MSYS parents, empty when there is no `ps`.
fn msys_listing(sweep: &Sweep) -> String {
    let ran = run_program(&Program { program: "ps", args: &["-W"], cwd: &sweep.cwd, env: &sweep.env, stdin: None, limit_ms: Some(LISTING_LIMIT_MS) });
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

/// This process, its parent and every process above them.
fn own_line(table: &[Proc], self_pid: u32) -> Vec<u32> {
    let mut line = vec![self_pid];
    while let Some(above) = table.iter().find(|p| p.pid == line[line.len() - 1]).map(|p| p.ppid).filter(|pid| !line.contains(pid)) {
        line.push(above);
    }
    line
}

/// Ends what `table` shows left over through `end`, never a claude or a process of [`own_line`]. It files a kit bug per
/// runaway and keeps the report lines.
pub fn run_sweep(sweep: &Sweep, table: &[Proc], end: &mut dyn FnMut(&Proc) -> bool) {
    let self_pid = std::process::id();
    // A "now" before this process started is not on the table's clock, so no age can be read from it.
    if table.iter().any(|p| p.pid == self_pid && p.started_ms > sweep.now_ms as f64) {
        return;
    }
    let own = own_line(table, self_pid);
    let found = |pid: u32| table.iter().find(|p| p.pid == pid && !own.contains(&pid) && !is_claude(p));
    let mut lines = Vec::new();
    // On Windows the MSYS listing is read only when a watcher is running at all.
    let windows = sweep.env.is_windows();
    let msys = (windows && rules::has_watchers(table)).then(|| msys_listing(sweep));
    let watchers = if windows && msys.is_none() { Vec::new() } else { rules::orphan_watchers(table, msys.as_deref(), self_pid) };
    let mut kinds: Vec<String> = Vec::new();
    let mut count = 0;
    for (pid, name) in watchers {
        if found(pid).is_some_and(&mut *end) {
            count += 1;
            if !kinds.contains(&name) {
                kinds.push(name);
            }
        }
    }
    if count > 0 {
        lines.push(format!("orphan-reaper: ended {count} orphaned shell watcher(s) ({}) whose parent had exited", kinds.join("/")));
    }
    let skip = |name: &str| path_excluded(&sweep.root, CHECK_ID, name);
    let mut names: Vec<String> = Vec::new();
    let mut trees = 0;
    for root in rules::runaway_roots(table, sweep.now_ms, self_pid, &skip) {
        let ended = kill_tree(table, root.pid, self_pid, &mut |pid| found(pid).is_some_and(&mut *end).then_some(()).ok_or_else(String::new));
        if ended.is_empty() {
            continue;
        }
        trees += 1;
        if !names.contains(&root.exe) {
            names.push(root.exe.clone());
        }
        // The command line stays out: kit tickets are public.
        let ticket = json!({
            "shape": format!("runaway-process:{}:{}", root.reason, root.exe),
            "title": format!("runaway {} ({}) ended after {} min", root.exe, root.reason, root.age_min),
            "detail": format!("{} pid {}, {} min old, cpu/age {}, reason {}. The command line is not recorded: kit tickets are public.", root.exe, root.pid, root.age_min, root.ratio, root.reason),
            "project": "claude-kit",
        });
        file_tickets(&sweep.env, &sweep.kit_root, &sweep.cwd, &[ticket]);
    }
    if trees > 0 {
        lines.push(format!("runaway-process: ended {trees} runaway process tree(s) ({}) left by Bash-tool shells", names.join("/")));
    }
    // A report that cannot be written loses one line of housekeeping news.
    let _ = write_report(&lines, &sweep.env);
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
            for line in take_report(&call.env) {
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
