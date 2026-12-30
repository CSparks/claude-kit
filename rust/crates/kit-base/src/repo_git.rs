//! Git on the repository that holds a folder. The repository is found and judged here and named to git, which then searches
//! for none: a `.git` it would find by itself can lead to another machine.

use std::io::ErrorKind;

use crate::env::Env;
use crate::repo_fs::{holder_of, Holder};
use crate::runner::{run_program, Ending, Program, Ran};

/// No bare repository is taken for the folder's own, and no program the repository's settings name runs as a hook or a monitor.
const SETTINGS: [&str; 6] = ["-c", "safe.bareRepository=explicit", "-c", "core.hooksPath=/dev/null", "-c", "core.fsmonitor=false"];

/// Why git is not started for a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outside {
    /// No repository holds it.
    NoRepo,
    /// `Holder::Refused`.
    Refused,
}

/// What stands before a git command about the folder `dir`, and the environment it runs in: what the session points git at
/// does not count.
pub fn named(dir: &str, env: &Env) -> Result<(Vec<String>, Env), Outside> {
    let (top, git_dir) = match holder_of(dir) {
        Holder::Repo { top, git_dir } => (top, git_dir),
        Holder::Nothing => return Err(Outside::NoRepo),
        Holder::Refused => return Err(Outside::Refused),
    };
    let mut before: Vec<String> = SETTINGS.iter().map(|word| (*word).to_string()).collect();
    before.extend([format!("--git-dir={git_dir}"), format!("--work-tree={top}")]);
    Ok((before, env.git_by_folder()))
}

/// `git <args>` in the folder `dir`, with `input` to read and `extra` set in its environment.
pub fn run(dir: &str, args: &[&str], input: Option<&[u8]>, limit_ms: Option<u64>, env: &Env, extra: &[(&str, &str)]) -> Result<Ran, Outside> {
    let (before, mut env) = named(dir, env)?;
    extra.iter().for_each(|(name, value)| env.set(name, value));
    let args: Vec<&str> = before.iter().map(String::as_str).chain(args.iter().copied()).collect();
    Ok(run_program(&Program { program: "git", args: &args, cwd: dir, env: &env, stdin: input, limit_ms }))
}

impl From<Outside> for Ran {
    fn from(why: Outside) -> Ran {
        let kind = if why == Outside::NoRepo { ErrorKind::NotFound } else { ErrorKind::PermissionDenied };
        Ran { ending: Ending::NotStarted(kind), stdout: Vec::new(), stderr: Vec::new() }
    }
}
