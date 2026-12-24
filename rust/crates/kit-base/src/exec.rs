//! Shell-free process execution: arguments go through as a list, the caller's environment is the child's, and no
//! console window opens on Windows.

use std::process::{Command, Output, Stdio};

use crate::env::Env;
use crate::jspath::{self, Style};
use crate::jstext;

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

fn command(program: &str, args: &[&str], cwd: &str, env: &Env) -> Command {
    let mut command = Command::new(program);
    command.args(args).env_clear().envs(env.iter()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.current_dir(cwd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A git read that takes no lock to refresh the index, so an ended process leaves no `index.lock`.
fn git_output(args: &[&str], cwd: &str, env: &Env) -> std::io::Result<Output> {
    command("git", args, cwd, env).env("GIT_OPTIONAL_LOCKS", "0").output()
}

/// Standard output, "" when git failed or could not start.
pub fn git(args: &[&str], cwd: &str, env: &Env) -> String {
    match git_output(args, cwd, env) {
        Ok(output) if output.status.success() => text(&output.stdout),
        _ => String::new(),
    }
}

/// `git`, telling failure from empty output.
pub fn git_try(args: &[&str], cwd: &str, env: &Env) -> GitOutcome {
    match git_output(args, cwd, env) {
        Ok(output) if output.status.success() => GitOutcome { ok: true, out: text(&output.stdout) },
        Ok(output) => {
            let said = text(&output.stderr);
            let out = if said.is_empty() { format!("Command failed: git {}", args.join(" ")) } else { said };
            GitOutcome { ok: false, out }
        }
        Err(error) => GitOutcome { ok: false, out: error.to_string() },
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
        return command("where", &[tool], cwd, env).output().is_ok_and(|output| output.status.success());
    }
    on_posix_path(tool, env).is_some()
}

/// Exit code and output; a non-zero exit is data. A command that cannot start or is killed has code 1.
pub fn run_status(cmd: &str, args: &[&str], cwd: &str, env: &Env) -> RunStatus {
    match command(cmd, args, cwd, env).output() {
        Ok(output) if output.status.success() => RunStatus { code: 0, out: text(&output.stdout) },
        Ok(output) => RunStatus { code: output.status.code().unwrap_or(1), out: text(&output.stdout) + &text(&output.stderr) },
        Err(_) => RunStatus { code: 1, out: String::new() },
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
