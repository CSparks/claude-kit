//! Ends the Bash-tool shell tree behind a background task whose owner is gone (hooks/lib/task-kill.mjs). A subagent
//! cannot stop a task once it has stopped, so its shell is found by the command text under a claude process.

use std::sync::LazyLock;

use hook_session_rules::process_tree::{has_claude_ancestor, kill_tree, process_table, system_kill, tool_shells, Proc};
use kit_base::jstext;
use kit_base::Env;
use kit_store::questions::orphan_shells::Orphan;

const SNIPPET_UNITS: usize = 60;
const MIN_SNIPPET_UNITS: usize = 12;

fn broker_command(command: &str) -> bool {
    let has = |part: &str| command.contains(part);
    has("broker.mjs") || has("scripts/broker/") || has("scripts\\broker\\") || has("target/broker") || has("target\\broker")
}

static BROKER_WAIT: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"(?:^|[\\/\s])(?:wait|watch)\.mjs\b").expect("a fixed pattern"));

fn squash(text: &str) -> String {
    text.chars().filter(|c| !matches!(c, '"' | '\'' | '\\') && !jstext::is_space(*c)).collect()
}

/// The text a task's shell is matched by; `None` for a command too short to match safely or a broker's own.
pub fn snippet(command: &str) -> Option<String> {
    let units: Vec<u16> = squash(command).encode_utf16().take(SNIPPET_UNITS).collect();
    let skipped = units.len() < MIN_SNIPPET_UNITS || (broker_command(command) && !BROKER_WAIT.is_match(command));
    (!skipped).then(|| String::from_utf16_lossy(&units))
}

/// The pids ended for each task that had a shell tree, in the order given.
pub fn kill_in(table: &[Proc], orphans: &[Orphan], self_pid: u32, kill: &mut dyn FnMut(u32) -> Result<(), String>) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for orphan in orphans {
        let Some(wanted) = snippet(&orphan.command) else { continue };
        let shells = tool_shells(table).into_iter().filter(|s| has_claude_ancestor(table, s.pid) && squash(&s.command).contains(&wanted));
        let ended: usize = shells.map(|s| kill_tree(table, s.pid, self_pid, kill).len()).sum();
        if ended > 0 {
            out.push((orphan.id.clone(), ended));
        }
    }
    out
}

/// [`kill_in`] on the machine's process table. Starts one program to read it and one for each process ended.
pub fn kill_orphan_tasks(orphans: &[Orphan], now_ms: i64, cwd: &str, env: &Env) -> Result<Vec<(String, usize)>, String> {
    if orphans.is_empty() {
        return Ok(Vec::new());
    }
    let table = process_table(now_ms, cwd, env)?;
    Ok(kill_in(&table, orphans, std::process::id(), &mut |pid| system_kill(pid, cwd, env)))
}
