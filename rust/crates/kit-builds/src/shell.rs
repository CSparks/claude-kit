//! The shell a run's command goes to, and the text it gets. On Windows that is the bash of Git for Windows, looked up from
//! the Git install: a bare `bash` on PATH may be the one of WSL, which sees neither drive paths nor the Windows programs.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use kit_base::Env;
use regex::Regex;

pub const BASH_MISSING: &str = "builds --run: Git for Windows bash was not found (checked the git on PATH, GIT_INSTALL_ROOT and Program Files), and a bare `bash` on this PATH may be WSL. Launch the call from the Bash tool, whose shell is Git bash.";
const PUSH_GATE: &str = "scripts/broker/push-gate.mjs";
const LEVELS_ABOVE_GIT: usize = 4;
static NAMES_A_PUSH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bgit\b[^\n]*\bpush\b").expect("fixed pattern"));

fn install_roots(env: &Env) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = env.non_empty("GIT_INSTALL_ROOT").map(PathBuf::from).into_iter().collect();
    for dir in std::env::split_paths(env.get("PATH").unwrap_or("")) {
        if ["git.exe", "git"].iter().any(|name| dir.join(name).exists()) {
            roots.extend(dir.ancestors().take(LEVELS_ABOVE_GIT).map(Path::to_path_buf));
        }
    }
    roots.extend(["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"].iter().filter_map(|name| env.non_empty(name)).map(|dir| Path::new(dir).join("Git")));
    roots.extend(env.non_empty("LOCALAPPDATA").map(|dir| Path::new(dir).join("Programs").join("Git")));
    roots
}

/// The program a command is handed to with `-c`, `None` when Windows has no Git bash.
pub fn program(env: &Env) -> Option<String> {
    if !cfg!(windows) {
        return Some("sh".to_string());
    }
    let candidates = install_roots(env).into_iter().flat_map(|root| [root.join("usr/bin/bash.exe"), root.join("bin/bash.exe")]);
    candidates.into_iter().find(|bash| bash.exists()).map(|bash| bash.to_string_lossy().replace('/', "\\"))
}

/// Whether the shell knows `pipefail`, so that a pipeline ends with the exit of its first failing stage. Bash does.
pub fn applies_pipefail(program: &str) -> bool {
    cfg!(windows) || Command::new(program).args(["-c", "(set -o pipefail) 2>/dev/null"]).status().is_ok_and(|status| status.success())
}

fn quoted(path: &str) -> String {
    format!("'{}'", path.replace('\\', "/").replace('\'', "'\\''"))
}

/// The text the shell runs. A command that pushes runs the repository's pre-push hook ahead of `git push`, so a long one
/// does not hold the connection open.
pub fn script(command: &str, kit_root: &str) -> String {
    let gate = if NAMES_A_PUSH.is_match(command) {
        let gate = quoted(&crate::record::join(&[kit_root, PUSH_GATE]));
        format!("git() {{ case \" $* \" in *\" push \"*) 'node' {gate} \"$@\" || return $?;; esac; command git \"$@\"; }}\n")
    } else {
        String::new()
    };
    format!("(set -o pipefail) 2>/dev/null && set -o pipefail\n{gate}{command}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn the_bash_of_git_is_found_whatever_bash_is_on_the_path() {
        let found = program(&Env::from_process()).expect("Git for Windows");
        assert!(found.to_lowercase().contains("\\git\\") && Path::new(&found).exists(), "{found}");
        assert_eq!(program(&Env::from_pairs([("PATH", "C:\\WINDOWS\\system32")])), None);
    }

    #[test]
    fn only_a_command_that_pushes_gets_the_hook_run_first() {
        assert!(script("git add x && git push origin main", "D:/k it").contains("'D:/k it/scripts/broker/push-gate.mjs' \"$@\""));
        assert_eq!(script("git status", "D:/k"), "(set -o pipefail) 2>/dev/null && set -o pipefail\ngit status");
    }
}
