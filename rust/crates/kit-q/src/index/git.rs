//! One git program per question, asked of a folder.

use kit_base::runner::Ran;
use kit_base::{repo_git, Env};

/// `git <args>` in `dir`, with `input` to read. It is not started where no repository of a local drive holds the folder.
pub fn run(dir: &str, args: &[&str], input: Option<&[u8]>, limit_ms: Option<u64>, env: &Env) -> Ran {
    repo_git::run(dir, args, input, limit_ms, env, &[]).unwrap_or_else(Ran::from)
}

/// What git wrote, `None` when it failed.
pub fn output(dir: &str, args: &[&str], input: Option<&[u8]>, env: &Env) -> Option<Vec<u8>> {
    let ran = run(dir, args, input, None, env);
    ran.succeeded().then_some(ran.stdout)
}

pub fn output_text(dir: &str, args: &[&str], env: &Env) -> Option<String> {
    output(dir, args, None, env).map(|out| String::from_utf8_lossy(&out).into_owned())
}

#[cfg(test)]
mod tests {
    use std::io::ErrorKind;

    use super::*;
    use hook_core::testing::TempDir;
    use kit_base::runner::Ending;

    const FAR: &str = "//kit-no-such-host.invalid/share";

    #[test]
    fn git_is_not_started_where_it_would_ask_another_machine() {
        let dir = TempDir::new("q-git-far");
        dir.write("pointed/.git", &format!("gitdir: {FAR}/git\n"));
        dir.write("pointed/nested/.git/empty", "");
        // A bare layout a repo can hold as plain files.
        dir.write("bare/HEAD", "ref: refs/heads/main\n");
        dir.write("bare/commondir", &format!("{FAR}/git\n"));
        dir.write("bare/objects/x", "");
        dir.write("bare/refs/x", "");
        let env = Env::from_process();
        for place in [dir.path("pointed"), dir.path("pointed/nested"), dir.path("bare"), dir.path("bare/refs"), FAR.to_string()] {
            assert!(matches!(run(&place, &["status"], None, None, &env).ending, Ending::NotStarted(ErrorKind::PermissionDenied)), "{place}");
        }
        assert_eq!(env.starts(), 0);
    }
}
