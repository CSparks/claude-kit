use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use hook_core::testing::{TempDir, TestCall};
use hook_orphan_reaper::rules::{orphan_watchers, runaway_roots};
use hook_orphan_reaper::{run_sweep, system, OrphanReaper, Sweep, CHECK};
use hook_parity::{node, Pair};
use hook_session_rules::process_tree::Proc;
use kit_base::Env;
use serde_json::{json, Value};

const NOW: i64 = 10_000_000_000;
const MIN: f64 = 60_000.0;
const SHELL: &str = "bash -c source /x/shell-snapshots/snapshot-bash-1.sh";

fn process(pid: u32, ppid: u32, name: &str, age_min: f64, cpu_share: f64, command: &str) -> Proc {
    let age = age_min * MIN;
    Proc { pid, ppid, name: name.into(), started_ms: NOW as f64 - age, cpu_ms: age * cpu_share, command: command.into() }
}

/// A hot shell child, a stdin python with a hot child, an idle one, a claude, a broker's, a young one and two hooks.
fn table() -> Vec<Proc> {
    vec![
        process(10, 9, "claude.exe", 90.0, 0.9, "claude"),
        process(11, 10, "bash.exe", 60.0, 0.0, SHELL),
        process(20, 11, "python.exe", 30.0, 0.9, "python run.py"),
        process(21, 11, "python.exe", 30.0, 0.0, "python -"),
        process(22, 21, "sh.exe", 20.0, 0.9, "sh spin"),
        process(23, 11, "python.exe", 30.0, 0.1, "python run.py"),
        process(24, 11, "claude.exe", 30.0, 0.9, "claude"),
        process(25, 11, "bash.exe", 30.0, 0.9, "bash target/broker/x"),
        process(26, 11, "python.exe", 1.0, 0.9, "python -"),
        process(30, 4, "node.exe", 30.0, 0.0, "node compat-run.mjs x"),
        process(31, 10, "node.exe", 30.0, 0.0, "node compat-run.mjs y"),
    ]
}

#[test]
fn the_runaways_of_a_table_are_the_ones_the_hook_finds() {
    let rows: Vec<Value> = table()
        .iter()
        .map(|p| json!({ "pid": p.pid, "ppid": p.ppid, "name": p.name, "startedMs": p.started_ms, "cpuMs": p.cpu_ms, "command": p.command }))
        .collect();
    let javascript = node(
        "const { runawayRoots } = await import('./hooks/lib/runaway.mjs'); print(runawayRoots(input.table, { now: input.now }).map((r) => [r.pid, r.reason, r.ageMin, Math.round(r.ratio * 100), r.exe]));",
        &json!({ "table": rows, "now": NOW }),
    );
    let found = runaway_roots(&table(), NOW, 999, &|_| false);
    let rust: Vec<Value> = found.iter().map(|r| json!([r.pid, r.reason, r.age_min, (r.ratio * 100.0).round() as i64, r.exe])).collect();
    assert_eq!(json!(rust), javascript);
    assert_eq!(found.iter().map(|r| r.pid).collect::<Vec<_>>(), [20, 21, 30]);
}

#[test]
fn a_watcher_is_an_orphan_by_its_msys_parent_and_else_by_its_windows_one() {
    let table = vec![process(100, 1234, "rg.exe", 1.0, 0.0, "rg x"), process(200, 200_000, "tail.exe", 1.0, 0.0, "tail -f")];
    let listing = "      PID    PPID    PGID     WINPID   TTY         UID    STIME COMMAND\n\
                   5 1 5 900 ? 1 10:00:00 /usr/bin/bash\n\
                   6 5 5 200 ? 1 10:00:00 /usr/bin/tail\n\
                   7 77 5 300 ? 1 10:00:00 /usr/bin/grep\n\
                   8 0 0 100 ? 0 Dec 24 C:\\tools\\rg.exe\n";
    let pids: Vec<u32> = orphan_watchers(&table, Some(listing), 999).iter().map(|w| w.0).collect();
    assert_eq!(pids, [300, 100], "the tail has a live MSYS shell");
}

#[test]
fn a_sweep_ends_the_trees_leaf_first_and_reports_them() {
    let dir = TempDir::new("reap");
    let mut env = Env::default();
    env.set("CLAUDE_KIT_REAP_STAMP_DIR", &dir.path("state"));
    // No kit folder, so the bug filing finds no script to run.
    let sweep = Sweep { env, kit_root: dir.path("nokit"), cwd: dir.path(""), root: dir.path(""), now_ms: NOW };
    let mut ended = Vec::new();
    // This process sits under a runaway, and both are spared; started after "now", it shows a clock the table is not on.
    let with_me = |age_min: f64| {
        let mut rows = table();
        rows.push(process(std::process::id(), 20, "python.exe", age_min, 0.9, "python x"));
        rows
    };
    run_sweep(&sweep, &with_me(-1.0), &mut |p| {
        ended.push(p.pid);
        true
    });
    assert!(ended.is_empty(), "{ended:?}");
    run_sweep(&sweep, &with_me(30.0), &mut |p| {
        ended.push(p.pid);
        true
    });
    assert_eq!(ended, [22, 21, 30]);
    let report = std::fs::read_to_string(dir.path("state/orphan-reaper.report")).expect("a report");
    assert_eq!(report, "runaway-process: ended 2 runaway process tree(s) (python/node) left by Bash-tool shells\n");
}

#[test]
fn the_service_what_started_it_and_every_claude_are_spared_inside_a_tree_that_ends() {
    let dir = TempDir::new("reap-own");
    let mut env = Env::default();
    env.set("CLAUDE_KIT_REAP_STAMP_DIR", &dir.path("state"));
    let sweep = Sweep { env, kit_root: dir.path("nokit"), cwd: dir.path(""), root: dir.path(""), now_ms: NOW };
    let me = std::process::id();
    // A runaway holds a claude with a hot child, and a shell that started the service, which has a hot child of its own.
    let mut rows = vec![
        process(11, 10, "bash.exe", 60.0, 0.0, SHELL),
        process(20, 11, "python.exe", 30.0, 0.9, "python run.py"),
        process(21, 20, "claude.exe", 30.0, 0.9, "claude"),
        process(22, 21, "python.exe", 30.0, 0.9, "python of-claude.py"),
        process(23, 20, "bash.exe", 30.0, 0.9, "bash start.sh"),
        process(me, 23, "hook-service.exe", 25.0, 0.9, "hook-service"),
        process(24, me, "python.exe", 20.0, 0.9, "python below.py"),
        process(25, 20, "sh.exe", 20.0, 0.9, "sh spin"),
        process(40, 2, "tail.exe", 20.0, 0.0, "tail -f"),
    ];
    let sweep_of = |rows: &[Proc]| {
        let mut ended = Vec::new();
        run_sweep(&sweep, rows, &mut |p| {
            ended.push(p.pid);
            true
        });
        ended.retain(|pid| *pid != 40);
        ended
    };
    assert_eq!(sweep_of(&rows), [25, 24], "20 and 23 are above the service");
    // The shell that started the service has exited, so the runaway is no longer above it.
    rows.retain(|p| p.pid != 23);
    assert_eq!(sweep_of(&rows), [25, 20]);
}

#[test]
fn a_process_is_ended_only_with_the_start_time_read_for_it() {
    let (program, args): (&str, &[&str]) = if cfg!(windows) { ("ping", &["-n", "30", "127.0.0.1"]) } else { ("sleep", &["30"]) };
    let mut child = Command::new(program).args(args).stdout(Stdio::null()).spawn().expect("a child");
    let table = system::table();
    let mine = table.iter().find(|p| p.pid == child.id()).expect("the child is listed").clone();
    assert!(!system::end(&Proc { started_ms: mine.started_ms - 1000.0, ..mine.clone() }));
    assert!(child.try_wait().expect("asked").is_none(), "a reused pid is left alone");
    let own = table.iter().find(|p| p.pid == std::process::id()).expect("this test");
    assert!(!system::end(own));
    assert!(system::end(&mine));
    child.wait().expect("ended");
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
        call.assert_within(&reaper, reaper_budget()).expect("judged");
        STARTED.load(Ordering::SeqCst)
    };
    assert_eq!(at("a", NOW), 1);
    assert_eq!(at("b", NOW + 1), 1);
    assert_eq!(at("b", NOW + 2 * MIN as i64), 1);
    assert_eq!(at("a", NOW + 6 * MIN as i64), 2);
}

fn reaper_budget() -> hook_core::Budget {
    CHECK.budget()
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
