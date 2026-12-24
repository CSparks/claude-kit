use super::*;
use crate::stuck_hooks::{stuck_hooks, stuck_hooks_line};

fn proc(pid: u32, ppid: u32, name: &str, command: &str) -> Proc {
    Proc { pid, ppid, name: name.to_string(), command: command.to_string(), ..Proc::default() }
}

fn pids(found: Vec<&Proc>) -> Vec<u32> {
    found.iter().map(|p| p.pid).collect()
}

fn table() -> Vec<Proc> {
    vec![
        proc(10, 1, "claude.exe", "claude"),
        proc(20, 10, "bash.exe", "bash -c 'source /c/x/.claude/shell-snapshots/snapshot-bash-1.sh && eval sleep'"),
        proc(30, 20, "python.exe", "python x.py"),
        proc(31, 30, "claude.exe", "claude -p"),
        proc(32, 31, "node.exe", "node below-claude.js"),
        proc(33, 20, "node.exe", "node y.js"),
        proc(34, 33, "sh", "sh z.sh"),
        proc(40, 1, "bash.exe", "bash -c 'source shell-snapshots/snapshot-bash-2.sh'"),
    ]
}

#[test]
fn a_claude_process_is_never_a_shell_a_descendant_or_ended() {
    let table = table();
    assert_eq!(pids(tool_shells(&table)), [20, 40]);
    assert_eq!(pids(descendants_of(&table, 20)), [30, 33, 34]);
    assert!(has_claude_ancestor(&table, 30) && !has_claude_ancestor(&table, 40));
    let mut asked = Vec::new();
    let mut kill = |pid| {
        asked.push(pid);
        if pid == 33 { Err("gone".to_string()) } else { Ok(()) }
    };
    assert_eq!(kill_tree(&table, 20, 999, &mut kill), [34, 30, 20]);
    assert_eq!(asked, [34, 33, 30, 20]);
    let mut never = |_| -> Result<(), String> { panic!("nothing is ended") };
    assert!(kill_tree(&table, 10, 999, &mut never).is_empty());
    assert!(kill_tree(&table, 20, 20, &mut never).is_empty());
    assert!(kill_tree(&table, 7777, 999, &mut never).is_empty());
}

#[test]
fn a_loop_in_the_parent_ids_ends() {
    let table = vec![proc(5, 6, "a", ""), proc(6, 5, "b", "")];
    assert_eq!(pids(descendants_of(&table, 5)), [6, 5]);
    assert!(!has_claude_ancestor(&table, 5));
}

#[test]
fn the_tables_of_both_systems_are_read() {
    let windows = parse_windows("4\t1\tbash.exe\t116444736000000000\t20000\tbash -c \"a\tb\"\r\n\r\n");
    assert_eq!(windows, [Proc { pid: 4, ppid: 1, name: "bash.exe".into(), started_ms: 0.0, cpu_ms: 2.0, command: "bash -c \"a\tb\"".into() }]);
    let posix = parse_posix("  7  3 1-02:03:04 00:05 node node compat-run.mjs  x\n", 100_000_000);
    assert_eq!((posix[0].pid, posix[0].ppid, posix[0].name.as_str(), posix[0].command.as_str()), (7, 3, "node", "node compat-run.mjs x"));
    assert_eq!((posix[0].started_ms, posix[0].cpu_ms), (100_000_000.0 - 93_784_000.0, 5_000.0));
}

#[test]
fn only_a_hook_past_five_minutes_is_stuck() {
    let minutes = |m: f64| m * 60_000.0;
    let now = 100 * 60_000;
    let hook = |pid, ppid, age, command: &str| Proc { started_ms: now as f64 - minutes(age), cpu_ms: 3_000.4, ..proc(pid, ppid, "node.EXE", command) };
    let table = vec![
        Proc { started_ms: 0.0, ..proc(1, 0, "init", "init") },
        hook(100, 1, 9.0, "node compat-run.mjs lint.mjs"),
        hook(101, 555, 7.0, "node compat-run.mjs lint.mjs"),
        hook(102, 1, 4.0, "node compat-run.mjs lint.mjs"),
        hook(103, 1, 30.0, "node other.mjs"),
    ];
    let found = stuck_hooks(&table, now, 999);
    assert_eq!(found.iter().map(|s| (s.process.pid, s.orphaned)).collect::<Vec<_>>(), [(100, false), (101, true)]);
    assert_eq!(
        stuck_hooks_line(&table, now, 101).as_deref(),
        Some("STUCK KIT HOOKS: pid 100 node 9 min old, 3 s cpu. A hook ends in seconds; the orphan reaper ends the ones whose parent is gone or that spin, and the rest need a manual stop.")
    );
    assert_eq!(stuck_hooks_line(&table[..1], now, 999), None);
}

#[test]
fn a_child_this_test_started_is_ended_and_no_pid_below_two_is_asked() {
    let env = Env::from_process();
    let cwd = env.temp_dir();
    assert!(system_kill(0, &cwd, &env).is_err() && system_kill(1, &cwd, &env).is_err());
    let (program, args): (&str, &[&str]) = if cfg!(windows) { ("ping", &["-n", "30", "127.0.0.1"]) } else { ("sleep", &["30"]) };
    let mut child = std::process::Command::new(program).args(args).stdout(std::process::Stdio::null()).spawn().expect("the child starts");
    let ended = system_kill(child.id(), &cwd, &env);
    let status = child.wait().expect("the child is waited for");
    assert!(ended.is_ok() && !status.success(), "{ended:?} {status:?}");
}
