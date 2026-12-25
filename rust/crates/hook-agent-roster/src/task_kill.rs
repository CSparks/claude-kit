//! Ends the shell a stopped agent left running (hooks/lib/task-kill.mjs). The shell is known by the output file of its
//! call: Claude Code opens one per call, so the shell holding it, started by a Claude, is that call's and no other's.
//! The JavaScript matches the first 60 characters of the command, which every agent's builds share.

use hook_session_rules::machine;
use hook_session_rules::process_tree::{by_pid, end_all, is_claude, is_tool_shell, parent_of, tree_to_end, Proc};
use kit_base::Env;
use kit_store::questions::orphan_shells::Orphan;

use crate::file_holders::holders_of;

/// What came of the shells an agent left.
#[derive(Debug, Default, PartialEq)]
pub struct Done {
    /// The tasks whose shell was ended.
    pub ended: Vec<String>,
    /// A line for each shell ended, or left alone and why.
    pub lines: Vec<String>,
}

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

/// `table` has the parents the shells know. `end` ends one process.
pub fn end_shell_of(table: &[Proc], holders: &[u32], self_pid: u32, end: &mut dyn FnMut(&Proc) -> Result<bool, String>) -> Result<Option<(usize, Vec<String>)>, String> {
    let Some(shell) = call_shell(table, holders)? else { return Ok(None) };
    Ok(Some(end_all(&tree_to_end(table, shell, self_pid)?, end)))
}

/// Starts one program on Windows, and only when a shell is still there.
fn end_left_shell(orphan: &Orphan, cwd: &str, env: &Env) -> Result<Option<(usize, Vec<String>)>, String> {
    let holders = holders_of(&orphan.file, cwd, env)?;
    if holders.is_empty() {
        return Ok(None);
    }
    if !orphan.slug_folder {
        return Err("its output is not in the folder named after this project".to_string());
    }
    let table = machine::with_links(&machine::table()?, &machine::shell_links(cwd, env)?);
    end_shell_of(&table, &holders, std::process::id(), &mut machine::end)
}

/// A shell whose output is in a folder of another name is told, never ended (`orphan_shells::killable`).
pub fn end_left_shells(orphans: &[Orphan], cwd: &str, env: &Env) -> Done {
    let mut done = Done::default();
    for orphan in orphans {
        match end_left_shell(orphan, cwd, env) {
            Ok(None) => {}
            Ok(Some((ended, failed))) => {
                if ended > 0 {
                    done.ended.push(orphan.id.clone());
                    done.lines.push(format!("ended its background command {} ({ended} process(es))", orphan.id));
                }
                done.lines.extend(failed.iter().map(|why| format!("could not end {why}, of its background command {}", orphan.id)));
            }
            Err(why) => done.lines.push(format!("left its background command {} running: {why}", orphan.id)),
        }
    }
    done
}
