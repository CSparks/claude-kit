use super::*;
use crate::stuck_hooks::{stuck_hooks, stuck_hooks_line};

const ME: u32 = 999;
const TOOL: &str = "bash.exe -c \"source '/c/x/.claude/shell-snapshots/snapshot-bash-1.sh' && eval 'python x.py'\"";

/// `at` is the start in seconds.
fn proc(pid: u32, ppid: u32, name: &str, at: f64, command: &str) -> Proc {
    Proc { pid, ppid, name: name.to_string(), started_ms: at * 1000.0, cpu_ms: 0.0, command: command.to_string() }
}

fn pids(found: &[&Proc]) -> Vec<u32> {
    found.iter().map(|p| p.pid).collect()
}

/// A claude, its tool shell with two children and a grandchild, and this service beside them.
fn table() -> Vec<Proc> {
    vec![
        proc(10, 1, "claude.exe", 10.0, "claude"),
        proc(20, 10, "bash.exe", 20.0, TOOL),
        proc(30, 20, "python.exe", 30.0, "python x.py"),
        proc(33, 20, "node.exe", 30.0, "node y.js"),
        proc(34, 33, "sh", 31.0, "sh z.sh"),
        proc(ME, 1, "hook-service.exe", 5.0, "hook-service --root x"),
    ]
}

fn tree_of(table: &[Proc], pid: u32) -> Result<Vec<u32>, String> {
    let root = table.iter().find(|p| p.pid == pid).expect("listed");
    tree_to_end(table, root, ME).map(|tree| pids(&tree))
}

#[test]
fn a_tree_is_ended_children_first() {
    assert_eq!(tree_of(&table(), 20), Ok(vec![34, 33, 30, 20]));
}

#[test]
fn a_child_older_than_its_parent_is_not_its_child() {
    let mut rows = table();
    // The maintainer's program holds 30 as the pid of a launcher long gone, and 30 was given out again.
    rows.push(proc(40, 30, "game.exe", 2.0, "game"));
    rows.push(proc(41, 40, "helper.exe", 40.0, "helper"));
    assert_eq!(tree_of(&rows, 20), Ok(vec![34, 33, 30, 20]));
    let known = by_pid(&rows);
    assert_eq!(parent_of(&known, known[&40]), Ok(None));
    assert_eq!(pids(&ancestors(&known, known[&41]).expect("known")), [40]);
    assert_eq!(pids(&ancestors(&known, known[&34]).expect("known")), [33, 20, 10]);
}

#[test]
fn an_unknown_start_time_ends_nothing() {
    for (pid, hidden) in [(20, 0.0), (30, 0.0), (34, f64::NAN), (34, -1.0)] {
        let mut rows = table();
        rows.iter_mut().find(|p| p.pid == pid).expect("listed").started_ms = hidden;
        assert!(tree_of(&rows, 20).is_err(), "{pid} {hidden}");
    }
    let mut rows = table();
    rows[0].started_ms = 0.0;
    let known = by_pid(&rows);
    assert!(parent_of(&known, known[&20]).is_err(), "a hidden parent is not a gone one");
}

#[test]
fn a_table_without_the_reader_is_not_whole_and_ends_nothing() {
    let rows: Vec<Proc> = table().into_iter().filter(|p| p.pid != ME).collect();
    assert!(tree_of(&rows, 20).is_err());
}

#[test]
fn one_process_that_is_never_ended_keeps_its_whole_tree() {
    for (name, command) in [
        ("claude.exe", "claude -p"),
        ("node.exe", "node /usr/lib/node_modules/@anthropic-ai/claude-code/cli.js"),
        ("hook-service.exe", "hook-service --root x"),
        ("node.exe", "node D:\\kit\\scripts\\broker\\build-run.mjs cargo test"),
        ("kit-build.exe", "D:\\kit\\bin\\kit-build.exe cargo test"),
        ("node.exe", "node broker.mjs --serve"),
        ("explorer.exe", "C:\\WINDOWS\\Explorer.EXE"),
        ("WindowsTerminal.exe", "wt"),
        ("Code.exe", "\"C:\\Program Files\\Code.exe\" ."),
        ("nvim.exe", "nvim a.rs"),
        ("powershell.exe", "powershell.exe -NoExit -Command \"& 'claude'\""),
        ("powershell.exe", "\"C:\\A B\\powershell.exe\""),
        ("cmd.exe", "cmd /k build.bat"),
        ("bash.exe", "\"C:\\Program Files\\Git\\usr\\bin\\bash.exe\" --login -i"),
        ("bash.exe", ""),
    ] {
        let mut rows = table();
        rows.push(proc(50, 34, name, 50.0, command));
        assert!(tree_of(&rows, 20).is_err(), "{name} {command}");
        assert!(tree_of(&rows, 50).is_err(), "{name} {command}");
    }
    for (name, command) in [("bash.exe", "bash build.sh"), ("powershell.exe", "powershell -NoProfile -File x.ps1"), ("cmd.exe", "cmd /c dir"), ("cargo.exe", "cargo test")] {
        assert_eq!(never_ended(&proc(50, 34, name, 50.0, command)), None, "{name} {command}");
    }
}

#[test]
fn this_service_and_what_is_above_it_are_never_ended() {
    let mut rows = table();
    // Whatever the reading program is called, and though an agent's own shell started it.
    let me = rows.last_mut().expect("this service");
    *me = proc(ME, 34, "renamed.exe", 40.0, "renamed");
    for pid in [20, 33, 34, ME] {
        assert!(tree_of(&rows, pid).is_err(), "{pid}");
    }
    assert_eq!(tree_of(&rows, 30), Ok(vec![30]));
}

#[test]
fn a_loop_in_the_parent_ids_ends() {
    let rows = vec![proc(5, 6, "a", 1.0, ""), proc(6, 5, "b", 1.0, ""), proc(ME, 1, "me", 1.0, "")];
    let known = by_pid(&rows);
    assert_eq!(pids(&descendants_of(&rows, &rows[0])), [6]);
    assert_eq!(pids(&ancestors(&known, &rows[0]).expect("known")), [6]);
}

#[test]
fn both_command_lines_of_the_bash_tool_are_known_and_no_other() {
    let stdin_fed = "bash.exe -c \"IFS= read -r -d '' __claude_bytes >> \\\"$__CLAUDE_MARK_PATH\\\"\"";
    assert!(is_tool_shell(&proc(1, 0, "bash.exe", 1.0, TOOL)) && is_tool_shell(&proc(1, 0, "bash", 1.0, stdin_fed)));
    assert!(!is_tool_shell(&proc(1, 0, "bash.exe", 1.0, "bash build.sh")) && !is_tool_shell(&proc(1, 0, "grep.exe", 1.0, TOOL)));
}

#[test]
fn what_could_not_be_ended_is_told_and_what_had_gone_is_not_counted() {
    let rows = table();
    let tree: Vec<&Proc> = rows.iter().take(3).collect();
    let (ended, failed) = end_all(&tree, &mut |p| match p.pid {
        10 => Err("refused".to_string()),
        20 => Ok(false),
        _ => Ok(true),
    });
    assert_eq!((ended, failed), (1, vec!["claude 10: refused".to_string()]));
}

#[test]
fn a_stuck_hook_is_node_running_the_launcher_and_is_only_named() {
    let now = 100 * 60_000;
    let hook = |pid, ppid, age_min: f64, name: &str, command: &str| Proc { cpu_ms: 3_000.4, ..proc(pid, ppid, name, 6000.0 - age_min * 60.0, command) };
    let table = vec![
        proc(1, 0, "init", 1.0, "init"),
        hook(100, 1, 9.0, "node.EXE", "node D:/kit/hooks/compat-run.mjs lint.mjs"),
        hook(101, 555, 7.0, "node.EXE", "\"C:\\Program Files\\nodejs\\node.exe\" \"D:\\my kit\\hooks\\compat-run.mjs\" lint.mjs"),
        hook(102, 1, 4.0, "node.EXE", "node compat-run.mjs lint.mjs"),
        hook(103, 1, 30.0, "node.exe", "node other.mjs compat-run.mjs"),
        hook(104, 555, 30.0, "Code.exe", "Code.exe D:/kit/hooks/compat-run.mjs"),
        hook(105, 555, 30.0, "vim.exe", "vim compat-run.mjs"),
    ];
    let found = stuck_hooks(&table, now, 999);
    assert_eq!(found.iter().map(|s| (s.process.pid, s.orphaned)).collect::<Vec<_>>(), [(100, false), (101, true)]);
    assert_eq!(
        stuck_hooks_line(&table, now, 101).as_deref(),
        Some("STUCK KIT HOOKS: pid 100 node 9 min old, 3 s cpu. A hook ends in seconds. Nothing ends these: stop them by hand.")
    );
    assert_eq!(stuck_hooks_line(&table[..1], now, 999), None);
}
