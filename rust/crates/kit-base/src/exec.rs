//! Shell-free process execution: arguments go through as a list, the caller's environment is the child's, and no
//! console window opens on Windows.

use std::io;

use crate::env::Env;
use crate::jspath::{self, Style};
use crate::jstext;
use crate::runner::{run_program, Ending, Program, Ran};

/// How long `git` and `git_try` wait: a short hook's own limit.
pub const GIT_LIMIT_MS: u64 = 15_000;
/// How long `run`, `run_status` and `have` wait: the same.
pub const TOOL_LIMIT_MS: u64 = 15_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitOutcome {
    pub ok: bool,
    /// Standard output when `ok`, else what git said.
    pub out: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunStatus {
    pub code: i32,
    pub out: String,
}

fn limited(program: &str, args: &[&str], cwd: &str, env: &Env, limit_ms: u64) -> Ran {
    run_program(&Program { program, args, cwd, env, stdin: None, limit_ms: Some(limit_ms) })
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Standard output, "" when git failed, could not start or ran past `GIT_LIMIT_MS`. A caller to whom "" means
/// "nothing there" and who must not be wrong about it asks `git_try`.
pub fn git(args: &[&str], cwd: &str, env: &Env) -> String {
    let done = git_try(args, cwd, env);
    if done.ok { done.out } else { String::new() }
}

/// `git`, telling failure from empty output.
pub fn git_try(args: &[&str], cwd: &str, env: &Env) -> GitOutcome {
    git_try_within(args, cwd, env, GIT_LIMIT_MS)
}

/// `git_try` with its own limit; past it git and what it started are ended. It takes no lock to refresh the index, so
/// an ended call leaves no `index.lock`.
pub fn git_try_within(args: &[&str], cwd: &str, env: &Env, limit_ms: u64) -> GitOutcome {
    let mut env = env.clone();
    env.set("GIT_OPTIONAL_LOCKS", "0");
    let ran = limited("git", args, cwd, &env, limit_ms);
    let failed = |out: String| GitOutcome { ok: false, out };
    match ran.ending {
        Ending::Exited(Some(0)) => GitOutcome { ok: true, out: text(&ran.stdout) },
        Ending::Exited(_) if !ran.stderr.is_empty() => failed(text(&ran.stderr)),
        Ending::Exited(_) => failed(format!("Command failed: git {}", args.join(" "))),
        Ending::TimedOut => failed(format!("git {} was ended: it ran past {limit_ms} ms", args.join(" "))),
        Ending::NotStarted(kind) => failed(io::Error::from(kind).to_string()),
    }
}

fn on_posix_path(tool: &str, env: &Env) -> Option<String> {
    env.get("PATH")
        .unwrap_or("")
        .split(':')
        .filter(|dir| !dir.is_empty())
        .map(|dir| jspath::join(Style::Posix, &[dir, tool]))
        .find(|path| std::path::Path::new(path).exists())
}

/// True when a command line tool is on PATH.
pub fn have(tool: &str, cwd: &str, env: &Env) -> bool {
    if env.is_windows() {
        return limited("where", &[tool], cwd, env, TOOL_LIMIT_MS).succeeded();
    }
    on_posix_path(tool, env).is_some()
}

/// Exit code and output; a non-zero exit is data. A command that cannot start, is killed or runs past `TOOL_LIMIT_MS`
/// has code 1, and the last no output: half a listing is no listing.
pub fn run_status(cmd: &str, args: &[&str], cwd: &str, env: &Env) -> RunStatus {
    run_status_within(cmd, args, cwd, env, TOOL_LIMIT_MS)
}

/// `run_status` with its own limit.
pub fn run_status_within(cmd: &str, args: &[&str], cwd: &str, env: &Env, limit_ms: u64) -> RunStatus {
    let ran = limited(cmd, args, cwd, env, limit_ms);
    match ran.ending {
        Ending::Exited(Some(0)) => RunStatus { code: 0, out: text(&ran.stdout) },
        Ending::Exited(code) => RunStatus { code: code.unwrap_or(1), out: text(&ran.stdout) + &text(&ran.stderr) },
        Ending::TimedOut | Ending::NotStarted(_) => RunStatus { code: 1, out: String::new() },
    }
}

pub fn run(cmd: &str, args: &[&str], cwd: &str, env: &Env) -> String {
    run_status(cmd, args, cwd, env).out
}

fn package_json(path: &str) -> Option<serde_json::Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn bin_from_package(package_dir: &str, tool: &str) -> Option<String> {
    let manifest = package_json(&jspath::join(Style::native(), &[package_dir, "package.json"]))?;
    let bin = manifest.get("bin")?;
    let bin = match bin.as_object() {
        Some(map) => map.get(tool).filter(|v| !v.is_null()).or_else(|| map.values().next())?,
        None => bin,
    };
    Some(jspath::join(Style::native(), &[package_dir, bin.as_str()?]))
}

/// The folder of `tool` as Node resolves `<tool>/package.json` from `cwd`, `None` when its `exports` hide that file.
fn local_package(tool: &str, cwd: &str) -> Option<String> {
    let style = Style::native();
    let mut at = cwd.to_string();
    loop {
        let dir = jspath::join(style, &[&at, "node_modules", tool]);
        if let Some(manifest) = package_json(&jspath::join(style, &[&dir, "package.json"])) {
            let hidden = manifest.get("exports").is_some_and(|e| !e.is_null() && e.get("./package.json").is_none());
            return (!hidden).then(|| jspath::realpath(&dir).unwrap_or(dir));
        }
        let parent = jspath::dirname(style, &at);
        if parent == at {
            return None;
        }
        at = parent;
    }
}

/// A Node tool's script, so it can run as `node <script>`: the project's install, else the global one.
pub fn node_cli(tool: &str, cwd: &str, env: &Env) -> Option<String> {
    if let Some(local) = local_package(tool, cwd).and_then(|dir| bin_from_package(&dir, tool)) {
        return Some(local);
    }
    if env.is_windows() {
        let found = run("where", &[tool], cwd, env);
        let shim = jstext::trim(found.split('\n').next().unwrap_or(""));
        if shim.is_empty() {
            return None;
        }
        let style = Style::native();
        return bin_from_package(&jspath::join(style, &[&jspath::dirname(style, shim), "node_modules", tool]), tool);
    }
    on_posix_path(tool, env)
}
