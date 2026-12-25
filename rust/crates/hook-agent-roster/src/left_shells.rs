//! Names the shell a stopped agent left running (hooks/lib/task-kill.mjs, which ends it). Nothing is ended while a
//! session is open: the next session start tells what runs, for how long, whose it was and how to end it. The shell is
//! known by the output file of its call: Claude Code opens one per call, so the shell holding it, started by a Claude,
//! is that call's and no other's.

use hook_session_rules::machine;
use hook_session_rules::process_tree::{by_pid, is_claude, is_tool_shell, parent_of, tree_to_end, Proc};
use hook_session_rules::reap_notes::running;
use kit_base::Env;
use kit_store::questions::orphan_shells::Orphan;

use crate::file_holders::holders_of;

/// The one shell among `holders` that a Claude started for a Bash call. `None` when nothing holds the file any more.
pub fn call_shell<'a>(table: &'a [Proc], holders: &[u32]) -> Result<Option<&'a Proc>, String> {
    let known = by_pid(table);
    let held: Vec<&Proc> = holders.iter().filter_map(|pid| known.get(pid).copied()).filter(|p| !is_claude(p)).collect();
    // Below that shell Git Bash runs a second with the same command line; its parent is a shell, so it is not another call's.
    let mut shells = Vec::new();
    for process in held.iter().filter(|p| is_tool_shell(p)) {
        if parent_of(&known, process)?.is_some_and(is_claude) {
            shells.push(*process);
        }
    }
    match shells[..] {
        [shell] => Ok(Some(shell)),
        [] if held.is_empty() => Ok(None),
        [] => Err(format!("process {} holds its output, and no shell of a Claude does", held[0].pid)),
        _ => Err(format!("{} shells hold its output, so which one is its own is not certain", shells.len())),
    }
}

/// How the maintainer ends it. A tree that holds what is never ended is not offered for ending by hand.
fn how_to_end(table: &[Proc], shell: &Proc, task: &str, self_pid: u32) -> String {
    let in_session = format!("End it with TaskStop {task} in its session");
    match tree_to_end(table, shell, self_pid) {
        Ok(_) if cfg!(windows) => format!("{in_session}, or with: taskkill /PID {} /T /F", shell.pid),
        Ok(_) => format!("{in_session}, or with: kill {}", shell.pid),
        Err(why) => format!("{in_session}, not by its pid: {why}"),
    }
}

/// The line for one call `agent` left. `task` is its id and `command` what it ran.
pub fn line_for(table: &[Proc], holders: &[u32], agent: &str, (task, command): (&str, &str), self_pid: u32) -> Option<String> {
    match call_shell(table, holders) {
        Ok(None) => None,
        Ok(Some(shell)) => {
            let how = how_to_end(table, shell, task, self_pid);
            Some(format!("agent {agent} stopped and left {task} running, shell {}: {command}. {how}.{}", shell.pid, running(shell)))
        }
        Err(why) => Some(format!("agent {agent} stopped and may have left {task} running: {command}. Its shell is not certain: {why}.")),
    }
}

/// A line for each shell of `orphans` that still runs. Starts no program on Windows.
pub fn left_running(orphans: &[Orphan], agent: &str, clip: &dyn Fn(&str) -> String, cwd: &str, env: &Env) -> Vec<String> {
    let line = |orphan: &Orphan| {
        let told = (orphan.id.as_str(), clip(&orphan.command));
        let read = holders_of(&orphan.file, cwd, env).and_then(|holders| Ok((machine::table()?, holders)));
        match read {
            Ok((table, holders)) => line_for(&table, &holders, agent, (told.0, &told.1), std::process::id()),
            Err(why) => Some(format!("agent {agent} stopped and may have left {} running: {}. {why}.", told.0, told.1)),
        }
    };
    orphans.iter().filter_map(line).collect()
}
