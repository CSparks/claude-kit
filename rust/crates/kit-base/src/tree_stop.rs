//! Ending a program with everything it started, and telling when all of it is gone.

use std::process::{Child, Command};

use crate::process_table::{rows, tree_of, Row};
use crate::runner::StartedTree;
use crate::Env;

/// Gives the program a process group of its own where groups are how [`StoppedTree::stop`] reaches what it starts.
pub fn in_own_group(command: &mut Command) {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[cfg(not(unix))]
    let _ = command;
}

/// The processes that were told to end.
pub struct StoppedTree {
    members: Vec<Row>,
    #[cfg(unix)]
    group: Option<libc::pid_t>,
}

fn descendants(pid: u32) -> Vec<Row> {
    rows().map(|rows| tree_of(&rows, pid).into_iter().cloned().collect()).unwrap_or_default()
}

impl StoppedTree {
    /// Ends `child`, started by a command given to [`in_own_group`], and what `tree` holds of it. Without such a tree its
    /// descendants are found by their parents.
    #[cfg(windows)]
    pub fn stop(child: &mut Child, tree: &StartedTree, cwd: &str, env: &Env) -> StoppedTree {
        let members = tree.end_naming(child).unwrap_or_else(|| {
            let found = descendants(child.id());
            crate::exec::run_status("taskkill", &["/PID", &child.id().to_string(), "/T", "/F"], cwd, env);
            found
        });
        StoppedTree { members }
    }

    #[cfg(unix)]
    pub fn stop(child: &mut Child, _tree: &StartedTree, _cwd: &str, _env: &Env) -> StoppedTree {
        let members = descendants(child.id());
        let group = libc::pid_t::try_from(child.id()).ok();
        if let Some(group) = group {
            // SAFETY: `kill` takes plain numbers; a negative pid names the group made for this child.
            unsafe { libc::kill(-group, libc::SIGKILL) };
        }
        let _ = child.kill();
        StoppedTree { members, group }
    }

    /// Each process told to end, as `name pid`.
    pub fn names(&self) -> Vec<String> {
        self.members.iter().map(|member| format!("{} {}", member.name, member.pid)).collect()
    }

    /// Whether none of them runs. The caller has to have waited for the child itself.
    #[cfg(windows)]
    pub fn is_gone(&self) -> bool {
        let Some(now) = crate::process_table::rows() else { return false };
        !self.members.iter().any(|member| now.iter().any(|row| row.pid == member.pid && row.name == member.name))
    }

    #[cfg(unix)]
    pub fn is_gone(&self) -> bool {
        let Some(group) = self.group else { return true };
        // SAFETY: signal 0 only asks whether the group has a member.
        let is_there = unsafe { libc::kill(-group, 0) } == 0;
        !is_there && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
    }
}

#[cfg(test)]
mod tests {
    use std::process::Stdio;
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn what_a_shell_started_ends_with_it() {
        let env = Env::from_process();
        let cwd = std::env::temp_dir().to_string_lossy().into_owned();
        let (shell, args) = if cfg!(windows) { ("cmd", ["/C", "ping -n 60 127.0.0.1 & rem"]) } else { ("sh", ["-c", "sleep 60 & sleep 60; true"]) };
        let mut command = Command::new(shell);
        command.args(args).stdout(Stdio::null());
        in_own_group(&mut command);
        let mut child = command.spawn().unwrap();
        let children = || crate::process_table::rows().unwrap().into_iter().filter(|row| row.parent == child.id()).map(|row| row.pid).collect::<Vec<_>>();
        let began = Instant::now();
        while children().is_empty() && began.elapsed() < Duration::from_secs(20) {
            sleep(Duration::from_millis(20));
        }
        let started = children();
        assert!(!started.is_empty());

        let tree = StartedTree::closed(&child);
        let stopped = StoppedTree::stop(&mut child, &tree, &cwd, &env);
        assert!(started.iter().all(|pid| stopped.names().iter().any(|name| name.ends_with(&format!(" {pid}")))), "{:?}", stopped.names());
        child.wait().unwrap();
        while !stopped.is_gone() && began.elapsed() < Duration::from_secs(40) {
            sleep(Duration::from_millis(20));
        }
        assert!(stopped.is_gone());
        assert!(!crate::process_table::rows().unwrap().iter().any(|row| started.contains(&row.pid)));
    }
}
