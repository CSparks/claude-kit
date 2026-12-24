//! The git reads of scripts/broker/git.mjs that a hook reaches. Its commit, push and pre-image calls belong to the
//! daemon, which stays JavaScript.

use std::io::Write;
use std::process::{Command, Stdio};

use kit_base::{jstext, Env};

use super::spawn::spawn;

/// `spawnSync`'s default buffer: a longer stream fails the call.
const MAX_STREAM: usize = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Git {
    pub code: i32,
    /// Standard output, trimmed.
    pub out: String,
    /// Standard output followed by standard error.
    pub err: String,
}

/// Runs a git subcommand in `cwd`; a failure to start is exit 1.
pub fn git(args: &[&str], cwd: &str, env: &Env) -> Git {
    let ran = spawn("git", args, cwd, env, None);
    let out = String::from_utf8_lossy(&ran.stdout);
    let overflow = ran.stdout.len() > MAX_STREAM || ran.stderr.len() > MAX_STREAM;
    let err = format!("{out}{}", String::from_utf8_lossy(&ran.stderr));
    let code = if overflow { 1 } else { ran.status.unwrap_or(1) };
    Git { code, out: jstext::trim(&out).to_string(), err }
}

/// The sha `reference` names, empty when git cannot say.
pub fn rev_parse(cwd: &str, reference: &str, env: &Env) -> String {
    let found = git(&["rev-parse", reference], cwd, env);
    if found.code == 0 { found.out } else { String::new() }
}

/// The text of many tracked files at `reference`, read by one `git cat-file --batch`: (path, text) for the paths that are
/// files there, in the order asked.
pub fn show_files(cwd: &str, reference: &str, paths: &[&str], env: &Env) -> Vec<(String, String)> {
    if paths.is_empty() {
        return Vec::new();
    }
    let asked: String = paths.iter().map(|p| format!("{reference}:{p}\n")).collect();
    match batch(cwd, asked, env) {
        Some(out) => parse_batch(&out, paths),
        None => Vec::new(),
    }
}

fn batch(cwd: &str, input: String, env: &Env) -> Option<Vec<u8>> {
    let mut command = Command::new("git");
    command.args(["cat-file", "--batch"]).current_dir(cwd).env_clear().envs(env.iter());
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().ok()?;
    let mut stdin = child.stdin.take()?;
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let done = child.wait_with_output().ok()?;
    let _ = writer.join();
    done.status.success().then_some(done.stdout)
}

fn parse_batch(out: &[u8], paths: &[&str]) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let mut at = 0;
    for path in paths {
        let Some(eol) = out.get(at..).and_then(|rest| rest.iter().position(|&b| b == b'\n')).map(|i| at + i) else { break };
        let head = String::from_utf8_lossy(&out[at..eol]).into_owned();
        at = eol + 1;
        let mut words = head.split(' ').skip(1);
        let (kind, size) = (words.next(), words.next());
        let Some(size) = size else { continue };
        let size = size.parse::<usize>().unwrap_or(0);
        if kind == Some("blob") {
            let end = at.saturating_add(size).min(out.len());
            let text = String::from_utf8_lossy(&out[at.min(end)..end]).into_owned();
            match found.iter_mut().find(|(p, _)| p == path) {
                Some(row) => row.1 = text,
                None => found.push((path.to_string(), text)),
            }
        }
        at = at.saturating_add(size).saturating_add(1);
    }
    found
}
