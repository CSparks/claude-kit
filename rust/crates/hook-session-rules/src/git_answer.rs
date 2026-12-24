//! One git call with a time limit, telling a git that did not answer from one that failed: a timed-out call read as
//! empty text passes for "nothing there".

use kit_base::runner::{run_program, Ending, Program};
use kit_base::Env;

/// What one git call said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Read(String),
    /// Git exited non-zero or could not start.
    Failed,
    /// Git ran past its limit and was ended.
    Unread,
}

impl Answer {
    /// Standard output, "" unless git answered and succeeded.
    pub fn text(&self) -> &str {
        match self {
            Answer::Read(out) => out,
            _ => "",
        }
    }
}

/// Takes no lock to refresh an index.
pub(crate) fn ask(args: &[&str], cwd: &str, env: &Env, limit_ms: u64) -> Answer {
    let mut env = env.clone();
    env.set("GIT_OPTIONAL_LOCKS", "0");
    let ran = run_program(&Program { program: "git", args, cwd, env: &env, stdin: None, limit_ms: Some(limit_ms) });
    match ran.ending {
        Ending::Exited(Some(0)) => Answer::Read(String::from_utf8_lossy(&ran.stdout).into_owned()),
        Ending::TimedOut => Answer::Unread,
        _ => Answer::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_git_past_its_limit_is_not_read_as_empty() {
        let env = Env::from_process();
        let here = env!("CARGO_MANIFEST_DIR");
        assert_eq!(ask(&["-c", "alias.wait=!sleep 5", "wait"], here, &env, 300), Answer::Unread);
        assert_eq!(ask(&["no-such-command"], here, &env, 30_000), Answer::Failed);
        assert!(ask(&["version"], here, &env, 30_000).text().starts_with("git version"));
    }
}
