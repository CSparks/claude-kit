//! One git program per question, asked of a folder.

use std::io::ErrorKind;

use kit_base::repo_fs::git_stays_local;
use kit_base::runner::{run_program, Ending, Program, Ran};
use kit_base::Env;

/// `git -C <dir> <args>`, with `input` to read. It is not started where the folder or its `.git` leads off the local drives.
pub fn run(dir: &str, args: &[&str], input: Option<&[u8]>, limit_ms: Option<u64>, env: &Env) -> Ran {
    if !git_stays_local(dir) {
        return Ran { ending: Ending::NotStarted(ErrorKind::PermissionDenied), stdout: Vec::new(), stderr: Vec::new() };
    }
    let args = [&["-C", dir], args].concat();
    run_program(&Program { program: "git", args: &args, cwd: dir, env, stdin: input, limit_ms })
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
    use super::*;
    use hook_core::testing::TempDir;

    #[test]
    fn git_is_not_started_where_it_would_ask_another_machine() {
        let dir = TempDir::new("q-git-far");
        dir.write("pointed/.git", "gitdir: //kit-no-such-host.invalid/share/git\n");
        dir.write("pointed/src/a.rs", "x\n");
        let env = Env::from_process();
        for place in [dir.path("pointed"), dir.path("pointed/src"), "//kit-no-such-host.invalid/share".to_string()] {
            assert!(matches!(run(&place, &["status"], None, None, &env).ending, Ending::NotStarted(ErrorKind::PermissionDenied)), "{place}");
        }
        assert!(output_text(&dir.path("."), &["--version"], &env).is_some_and(|told| told.contains("git version")));
    }
}
