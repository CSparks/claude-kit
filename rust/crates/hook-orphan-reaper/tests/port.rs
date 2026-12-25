//! The sweep on made-up machines, with a stand-in for the ending, and what an event costs. No test here ends a process.

use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use hook_core::testing::{TempDir, TestCall};
use hook_orphan_reaper::rules::{decide, Decided};
use hook_orphan_reaper::{look, run_sweep, Machine, OrphanReaper, Sweep, CHECK};
use hook_parity::Pair;
use hook_session_rules::machine::{self, Link};
use hook_session_rules::process_tree::Proc;
use kit_base::Env;
use serde_json::json;

const NOW: i64 = 10_000_000_000;
const MIN: f64 = 60_000.0;
const NONE: [u32; 0] = [];
const SHELL: &str = "bash -c source /x/shell-snapshots/snapshot-bash-1.sh";
/// A Claude that has gone, and one that runs.
const GONE: u32 = 10;
const LIVE: u32 = 12;

fn process(pid: u32, ppid: u32, name: &str, age_min: f64, cpu_share: f64, command: &str) -> Proc {
    let age = age_min * MIN;
    Proc { pid, ppid, name: name.into(), started_ms: NOW as f64 - age, cpu_ms: age * cpu_share, command: command.into() }
}

fn link(pid: u32, parent: u32, session: u32, claude: u32) -> Link {
    Link { pid, parent, session, claude }
}

fn me() -> Proc {
    process(std::process::id(), 1, "hook-service.exe", 600.0, 0.0, "hook-service")
}

/// Shell 11 outlived its Claude. Below it a hot python with a child, a python on stdin, an idle one and a young one.
fn table() -> Vec<Proc> {
    vec![
        process(LIVE, 9, "claude.exe", 90.0, 0.9, "claude"),
        process(11, GONE, "bash.exe", 60.0, 0.0, SHELL),
        process(20, 11, "python.exe", 30.0, 0.9, "python run.py"),
        process(21, 11, "python.exe", 29.0, 0.0, "\"C:\\Users\\A B\\python.exe\" -"),
        process(22, 20, "sh.exe", 20.0, 0.9, "sh spin"),
        process(23, 11, "python.exe", 30.0, 0.1, "python run.py"),
        process(26, 11, "python.exe", 1.0, 0.9, "python -"),
        me(),
    ]
}

fn judged(table: &[Proc], links: &[Link], claude: u32) -> Vec<Decided> {
    decide(table, links, &|_| claude, NOW, std::process::id())
}

/// The pids that would be ended, each tree in its order.
fn to_end(table: &[Proc], links: &[Link], claude: u32) -> Vec<u32> {
    judged(table, links, claude).into_iter().filter_map(|d| d.tree.ok()).flatten().map(|p| p.pid).collect()
}

fn why_left(table: &[Proc], links: &[Link], claude: u32) -> Vec<String> {
    judged(table, links, claude).into_iter().filter_map(|d| d.tree.err()).collect()
}

#[test]
fn what_a_gone_sessions_shell_left_hanging_or_spinning_is_ended_with_its_children() {
    assert_eq!(to_end(&table(), &[], GONE), [22, 20, 21]);
}

#[test]
fn a_process_no_claude_started_is_not_looked_at() {
    assert_eq!(judged(&table(), &[], 0), []);
}

#[test]
fn nothing_under_a_live_session_is_ended_and_what_spins_there_is_named() {
    let mut rows = table();
    rows[1].ppid = LIVE;
    assert_eq!(to_end(&rows, &[], LIVE), NONE);
    let why = why_left(&rows, &[], LIVE);
    assert!(why.len() == 3 && why.iter().all(|w| w.contains("still running")), "{why:?}");
}

#[test]
fn a_claude_whose_start_is_hidden_or_whose_name_is_not_claude_counts_as_running() {
    let mut rows = table();
    rows.push(process(GONE, 1, "node.exe", 80.0, 0.0, "node app.js"));
    assert_eq!(to_end(&rows, &[], GONE), NONE);
    rows.last_mut().expect("it").started_ms = 0.0;
    assert_eq!(to_end(&rows, &[], GONE), NONE);
    // Its pid was given to a later program.
    rows.last_mut().expect("it").started_ms = NOW as f64 - 2.0 * MIN;
    assert_eq!(to_end(&rows, &[], GONE), [22, 20, 21]);
}

#[test]
fn a_job_with_no_tool_shell_above_it_may_be_meant_to_run() {
    let mut rows = table();
    rows.remove(1);
    assert_eq!(to_end(&rows, &[], GONE), NONE);
    let why = why_left(&rows, &[], GONE);
    assert!(why.iter().any(|w| w.contains("on purpose")), "{why:?}");
}

#[test]
fn one_opened_from_an_editor_an_agent_started_is_left() {
    let mut rows = table();
    rows[1] = process(11, GONE, "Code.exe", 60.0, 0.0, "Code.exe .");
    assert_eq!(to_end(&rows, &[], GONE), NONE);
}

#[test]
fn a_claude_or_a_build_queue_inside_the_tree_keeps_it() {
    for (name, command) in [("claude.exe", "claude -p"), ("node.exe", "node scripts/broker/broker.mjs")] {
        let mut rows = table();
        rows.push(process(27, 22, name, 10.0, 0.0, command));
        assert_eq!(to_end(&rows, &[], GONE), [21], "{name}");
    }
}

#[test]
fn a_program_that_got_a_reused_pid_as_parent_is_outside_the_tree() {
    let mut rows = table();
    rows.push(process(70, 20, "game.exe", 500.0, 0.0, "game"));
    assert_eq!(to_end(&rows, &[], GONE), [22, 20, 21]);
}

#[test]
fn a_parent_only_the_shell_knows_is_followed() {
    let mut rows = table();
    // Windows names the fork stub that started 20, long gone.
    rows[2].ppid = 5555;
    assert_eq!(to_end(&rows, &[], GONE), [21]);
    assert_eq!(to_end(&rows, &[link(20, 11, 7, GONE)], GONE), [22, 20, 21]);
}

fn watchers() -> Vec<Proc> {
    vec![process(LIVE, 9, "claude.exe", 90.0, 0.0, "claude"), process(100, 2, "tail.exe", 60.0, 0.0, "tail -f"), process(101, 3, "grep.exe", 60.0, 0.0, "grep x"), me()]
}

#[test]
fn watchers_are_ended_when_shell_and_session_are_gone_and_nothing_else_of_the_call_runs() {
    let rows = watchers();
    let links = [link(100, 0, 7, GONE), link(101, 0, 7, GONE)];
    assert_eq!(to_end(&rows, &links, 0), [100, 101]);
    assert_eq!(to_end(&rows, &[], GONE), NONE, "the shell call is not known");
    assert_eq!(judged(&rows, &[link(100, 11, 7, GONE)], 0), [], "its shell runs");
    assert_eq!(judged(&rows, &[link(100, 0, 7, 0), link(101, 0, 7, 0)], 0), [], "the maintainer's own");
    assert_eq!(to_end(&rows, &[link(100, 0, 7, LIVE), link(101, 0, 7, LIVE)], 0), NONE, "the session runs");
}

#[test]
fn a_watcher_a_live_program_may_read_is_left() {
    let mut rows = watchers();
    rows.push(process(102, 4, "node.exe", 60.0, 0.0, "node relay.js"));
    let links = [link(100, 0, 7, GONE), link(102, 0, 7, GONE)];
    assert_eq!(to_end(&rows, &links, 0), NONE);
    rows.pop();
    assert_eq!(to_end(&rows, &links, 0), NONE, "one the table does not show");
}

#[test]
fn a_young_watcher_or_one_with_a_live_or_hidden_parent_is_left() {
    let links = [link(100, 0, 7, GONE)];
    let with = |ppid: u32, age: f64, parent_start: f64| {
        let parent = Proc { started_ms: parent_start, ..process(2, 1, "node.exe", 80.0, 0.0, "node x.js") };
        vec![parent, process(100, ppid, "tail.exe", age, 0.0, "tail -f"), me()]
    };
    let long_ago = NOW as f64 - 80.0 * MIN;
    assert_eq!(to_end(&with(3, 60.0, long_ago), &links, 0), [100], "the same one with no parent");
    assert_eq!(to_end(&with(3, 4.0, long_ago), &links, 0), NONE);
    assert_eq!(to_end(&with(2, 60.0, long_ago), &links, 0), NONE);
    assert_eq!(to_end(&with(2, 60.0, 0.0), &links, 0), NONE);
}

fn sweep_in(dir: &TempDir) -> Sweep {
    let mut env = Env::default();
    env.set("CLAUDE_KIT_REAP_STAMP_DIR", &dir.path("state"));
    // No kit folder, so the bug filing finds no script to run.
    Sweep { env, kit_root: dir.path("nokit"), cwd: dir.path(""), root: dir.path(""), now_ms: NOW }
}

type Read<T> = Result<Vec<T>, String>;

/// The pids one sweep asked to end, and the report as it stands after it.
fn swept(dir: &TempDir, table: &dyn Fn() -> Read<Proc>, links: &dyn Fn() -> Read<Link>, refused: u32) -> (Vec<u32>, String) {
    let mut asked = Vec::new();
    let mut end = |p: &Proc| {
        asked.push(p.pid);
        if p.pid == refused { Err("the system refused to end it".to_string()) } else { Ok(true) }
    };
    run_sweep(&sweep_in(dir), &mut Machine { table, links, claude_of: &|_| GONE, end: &mut end });
    (asked, std::fs::read_to_string(dir.path("state/orphan-reaper.report")).unwrap_or_default())
}

#[test]
fn a_sweep_tells_what_it_ended_what_it_could_not_and_keeps_what_was_not_read_yet() {
    let dir = TempDir::new("reap");
    let (asked, first) = swept(&dir, &|| Ok(table()), &|| Ok(Vec::new()), 22);
    assert_eq!(asked, [22, 20, 21]);
    assert!(first.contains("ended python 20 (over half a processor core since it started): the Claude session that started it is gone"), "{first}");
    assert!(first.contains("could not end sh 22: the system refused"), "{first}");
    let (_, second) = swept(&dir, &|| Err("no table".to_string()), &|| Ok(Vec::new()), 0);
    assert!(second.starts_with(&first) && second.contains("the sweep failed: no table"), "{second}");
}

#[test]
fn a_listing_that_failed_ends_nothing_and_is_told() {
    let dir = TempDir::new("reap-failed");
    let (asked, report) = swept(&dir, &|| Ok(table()), &|| machine::read_links("5 1 5 500 42\n"), 0);
    assert!(asked.is_empty() && report.contains("cut off"), "{asked:?} {report}");
    let without_me = || Ok(table().into_iter().filter(|p| p.pid != std::process::id()).collect());
    let (asked, report) = swept(&dir, &without_me, &|| Ok(Vec::new()), 0);
    assert!(asked.is_empty() && report.contains("lacks this process"), "{report}");
    let ahead = || Ok(table().into_iter().map(|p| if p.pid == std::process::id() { Proc { started_ms: NOW as f64 + 1.0, ..p } } else { p }).collect());
    let (asked, report) = swept(&dir, &ahead, &|| Ok(Vec::new()), 0);
    assert!(asked.is_empty() && report.contains("the clock is behind"), "{report}");
    let (asked, report) = swept(&dir, &|| panic!("a crash"), &|| Ok(Vec::new()), 0);
    assert!(asked.is_empty() && report.contains("the sweep failed: it crashed"), "{report}");
}

#[test]
fn a_machine_with_no_suspect_asks_no_shell() {
    let dir = TempDir::new("reap-quiet");
    let quiet = || Ok(vec![me(), process(20, 11, "python.exe", 30.0, 0.1, "python run.py")]);
    let (asked, report) = swept(&dir, &quiet, &|| panic!("the shells are asked"), 0);
    assert!(asked.is_empty() && report.is_empty(), "{report}");
}

/// Reads the real machine and prints what a sweep would do. Ends nothing, files nothing, writes no report.
#[test]
#[ignore = "reads the real machine; run by name"]
fn a_dry_sweep_of_this_machine() {
    let env = Env::from_process();
    let cwd = env.temp_dir();
    let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).expect("after 1970").as_millis() as i64;
    let sweep = Sweep { env, kit_root: String::new(), cwd: cwd.clone(), root: cwd.clone(), now_ms };
    let links = || machine::shell_links(&sweep.cwd, &sweep.env);
    let mut never = |_: &Proc| -> Result<bool, String> { panic!("a dry sweep ends nothing") };
    let begun = std::time::Instant::now();
    let found = look(&sweep, &Machine { table: &machine::table, links: &links, claude_of: &machine::claude_of, end: &mut never }).expect("a whole reading");
    println!("DRY SWEEP: {} looked left over, read in {} ms", found.len(), begun.elapsed().as_millis());
    for d in &found {
        let verdict = d.tree.as_ref().map(|tree| format!("WOULD END {:?}", tree.iter().map(|p| (p.pid, &p.name)).collect::<Vec<_>>()));
        println!("{} {} {} started {}: {}", d.process.pid, d.process.name, d.kind.name(), d.process.started_ms, verdict.unwrap_or_else(|why| format!("left: {why}")));
    }
    let table = machine::table().expect("a table");
    for (p, kind) in hook_orphan_reaper::rules::suspects(&table, now_ms) {
        println!("suspect {} {} {} claude {}", p.pid, p.name, kind.name(), machine::claude_of(p.pid));
    }
}

static STARTED: AtomicUsize = AtomicUsize::new(0);

fn count(_: Sweep) {
    STARTED.fetch_add(1, Ordering::SeqCst);
}

#[test]
fn a_reap_is_started_once_an_interval_for_all_sessions() {
    let dir = TempDir::new("throttle");
    let reaper = OrphanReaper { claimed: AtomicI64::new(0), start: count };
    let at = |session: &str, now: i64| {
        let event = json!({ "hook_event_name": "PostToolUse", "session_id": session, "tool_name": "Bash" });
        let call = TestCall::new(event).now_ms(now).cwd(&dir.path("")).env("CLAUDE_KIT_REAP_STAMP_DIR", &dir.path("state"));
        call.assert_within(&reaper, CHECK.budget()).expect("judged");
        STARTED.load(Ordering::SeqCst)
    };
    assert_eq!(at("a", NOW), 1);
    assert_eq!(at("b", NOW + 1), 1);
    assert_eq!(at("b", NOW + 2 * MIN as i64), 1);
    assert_eq!(at("a", NOW + 6 * MIN as i64), 2);
}

#[test]
fn a_session_start_prints_the_kept_report_as_the_hook_does() {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).expect("after 1970").as_millis().to_string();
    let mut pair = Pair::new(|side| {
        // A fresh stamp: neither side may start a reap of the real table.
        side.write("stamps/orphan-reaper.report", "orphan-reaper: ended 1 orphaned shell watcher(s) (tail) whose parent had exited\nsecond\n");
    });
    for side in &mut pair.sides {
        let dir = format!("{}/../stamps", side.repo);
        std::fs::write(format!("{dir}/orphan-reaper.stamp"), &now).expect("a stamp");
        side.env.set("CLAUDE_KIT_REAP_STAMP_DIR", &dir);
    }
    let report = pair.compare(CHECK, |side| json!({ "hook_event_name": "SessionStart", "session_id": "parity", "cwd": side.repo, "source": "startup" }));
    assert!(report.javascript.stdout.contains("second"), "{}", report.javascript.stdout);
    assert_eq!(report.rust.stdout, report.javascript.stdout);
    for side in &pair.sides {
        let stamp = std::fs::read_to_string(format!("{}/../stamps/orphan-reaper.stamp", side.repo)).expect("the stamp");
        assert_eq!(stamp, now, "no reap was started");
    }
}
