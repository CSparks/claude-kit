//! The programs a publish runs, to their end and with no limit: a build and an archive take as long as they take.

use std::process::{Command, Stdio};

use kit_base::runner::{run_program, Ending, Program, Ran};
use kit_base::Env;

const STDERR_SHOWN: usize = 600;
/// Who commits an export, whatever this machine's git is set to.
const AS_PUBLISHER: [&str; 8] = ["-c", "user.email=publish@kit", "-c", "user.name=publish", "-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"];

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn ended(ending: Ending) -> String {
    match ending {
        Ending::Exited(Some(code)) => code.to_string(),
        Ending::Exited(None) => "a signal".to_string(),
        Ending::TimedOut => "timed out".to_string(),
        Ending::NotStarted(kind) => kind.to_string(),
    }
}

fn run(program: &str, args: &[&str], cwd: &str, stdin: Option<&[u8]>, env: &Env) -> Ran {
    run_program(&Program { program, args, cwd, env, stdin, limit_ms: None })
}

/// What `git` prints in `dir` under this machine's own settings.
pub fn git_bytes(dir: &str, args: &[&str], env: &Env) -> Result<Vec<u8>, String> {
    let ran = run("git", args, dir, None, env);
    if ran.succeeded() {
        return Ok(ran.stdout);
    }
    Err(format!("git {} failed in {dir} (exit {}): {}", args[0], ended(ran.ending), text(&ran.stderr).trim().chars().take(STDERR_SHOWN).collect::<String>()))
}

pub fn git(dir: &str, args: &[&str], env: &Env) -> Result<String, String> {
    git_bytes(dir, args, env).map(|out| text(&out))
}

/// [`git`] on an export, which nothing of this machine's own settings reaches.
pub fn git_in_export(dir: &str, args: &[&str], env: &Env) -> Result<String, String> {
    let all: Vec<&str> = AS_PUBLISHER.iter().chain(args).copied().collect();
    git(dir, &all, env).map_err(|why| why.replacen("git -c", &format!("git {}", args[0]), 1))
}

/// Unpacks the archive `tar` in `dir`. Every file takes the time of now, so cargo never takes the source of an older commit
/// for already built.
pub fn unpack(dir: &str, tar: &[u8], env: &Env) -> Result<(), String> {
    let ran = run("tar", &["-x", "-m"], dir, Some(tar), env);
    if ran.succeeded() { Ok(()) } else { Err(format!("tar extract failed ({}): {}", ended(ran.ending), text(&ran.stderr))) }
}

/// Runs a program whose output goes where this program's goes; its exit code.
pub fn shown(program: &str, args: &[&str], cwd: &str, env: &Env) -> Result<i32, String> {
    let mut command = Command::new(program);
    command.args(args).current_dir(cwd).env_clear().envs(env.iter()).stdin(Stdio::null());
    // A console of its own, so it outlives a harness that lets go of this one's.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let status = command.status().map_err(|why| format!("{program} did not start: {why}"))?;
    status.code().ok_or_else(|| format!("{program} was ended by a signal"))
}

/// What a program printed on both streams and whether it ended well, within `limit_ms`.
pub fn heard(program: &str, args: &[&str], cwd: &str, env: &Env, limit_ms: u64) -> (bool, String) {
    let ran = run_program(&Program { program, args, cwd, env, stdin: None, limit_ms: Some(limit_ms) });
    let said = text(&ran.stdout) + &text(&ran.stderr);
    let said = said.trim();
    (ran.succeeded(), if said.is_empty() { format!("{program} ended with {}", ended(ran.ending)) } else { said.to_string() })
}
