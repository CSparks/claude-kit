//! Git on the repository that holds a folder. The repository is found and judged here; git is then started at its top and may
//! look no higher, for a `.git` further up can lead to another machine. Git still finds it by itself, so that it refuses one
//! another user owns.

use std::io::ErrorKind;

use crate::env::Env;
use crate::jspath::{self, Style};
use crate::repo_fs::{holder_of, Holder};
use crate::runner::{run_program, Ending, Program, Ran};

const LIST_SEPARATOR: char = if cfg!(windows) { ';' } else { ':' };

/// What git is given wherever the kit reads a repository it does not know: no bare repository is taken for the folder's own, and
/// no program the repository's settings name runs as a hook or a monitor.
pub const SETTINGS: [&str; 6] = ["-c", "safe.bareRepository=explicit", "-c", "core.hooksPath=/dev/null", "-c", "core.fsmonitor=false"];

/// Why git is not started for a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outside {
    /// No repository holds it.
    NoRepo,
    /// `Holder::Refused`, or a folder no search can be ended above.
    Refused,
}

/// A folder in its repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub top: String,
    /// The folder relative to `top` with `/`, "" for the top itself.
    pub below: String,
}

pub fn place_of(dir: &str) -> Result<Place, Outside> {
    match holder_of(dir) {
        Holder::Repo { top, .. } => {
            let real = jspath::realpath(dir).ok_or(Outside::Refused)?;
            let below = jspath::slashed(&jspath::relative(Style::native(), &top, &real));
            Ok(Place { top, below })
        }
        Holder::Nothing => Err(Outside::NoRepo),
        Holder::Refused => Err(Outside::Refused),
    }
}

/// What stands before a git command at `top`, and the environment it runs in: no search goes above `top`, and what the
/// session points git at does not count.
pub fn at_top<'a>(top: &'a str, env: &Env) -> Result<(Vec<&'a str>, Env), Outside> {
    let above = jspath::dirname(Style::native(), top);
    // The list of such folders has no way to write one that holds its separator.
    if above.contains(LIST_SEPARATOR) {
        return Err(Outside::Refused);
    }
    let mut env = env.git_by_folder();
    env.set("GIT_CEILING_DIRECTORIES", &above);
    // It outranks the repository's own `core.worktree`; with no `GIT_DIR` beside it git still finds the repository itself.
    env.set("GIT_WORK_TREE", top);
    Ok(([&SETTINGS[..], &["-C", top]].concat(), env))
}

/// `git <args>` at the top of the repository that holds the folder `dir`, with `input` to read and `extra` set in its
/// environment: a path in `args` or in the answer is relative to that top. A git that refuses the repository's owner is one
/// that ran and failed.
pub fn run(dir: &str, args: &[&str], input: Option<&[u8]>, limit_ms: Option<u64>, env: &Env, extra: &[(&str, &str)]) -> Result<Ran, Outside> {
    let top = place_of(dir)?.top;
    let (before, mut env) = at_top(&top, env)?;
    extra.iter().for_each(|(name, value)| env.set(name, value));
    Ok(run_program(&Program { program: "git", args: &[&before, args].concat(), cwd: &top, env: &env, stdin: input, limit_ms }))
}

impl From<Outside> for Ran {
    fn from(why: Outside) -> Ran {
        let kind = if why == Outside::NoRepo { ErrorKind::NotFound } else { ErrorKind::PermissionDenied };
        Ran { ending: Ending::NotStarted(kind), stdout: Vec::new(), stderr: Vec::new() }
    }
}
