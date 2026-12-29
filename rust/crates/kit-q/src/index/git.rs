//! One git program per question, asked of a folder.

use kit_base::runner::{run_program, Program, Ran};
use kit_base::Env;

/// `git -C <dir> <args>`, with `input` to read.
pub fn run(dir: &str, args: &[&str], input: Option<&[u8]>, limit_ms: Option<u64>, env: &Env) -> Ran {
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
