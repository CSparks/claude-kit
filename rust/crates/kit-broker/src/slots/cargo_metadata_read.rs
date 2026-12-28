//! The `cargo metadata` document of the workspace a cargo command line builds (scripts/broker/cargo-metadata-read.mjs).

use std::io::ErrorKind;
use std::sync::{Arc, LazyLock};

use kit_base::jspath::{self, Style};
use kit_base::runner::{run_program, Ending, Program, Ran};
use kit_base::{jsjson, jstext, Env};
use kit_shell::js::SPACE_CLASS;
use regex::Regex;
use serde_json::Value;

const METADATA_TIMEOUT_MS: u64 = 20_000;
const RUSTC_TIMEOUT_MS: u64 = 10_000;

static HOST_LINE: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    Regex::new(&format!(r"(?m)^host:[{s}]*([^{s}]+)")).expect("fixed pattern")
});

fn flag_value<'a>(args: &'a [String], flags: &[&str]) -> &'a str {
    let end = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let list = &args[..end];
    for (i, arg) in list.iter().enumerate() {
        for flag in flags {
            if arg == flag {
                return list.get(i + 1).map_or("", String::as_str);
            }
            if let Some(value) = arg.strip_prefix(flag).and_then(|rest| rest.strip_prefix('=')) {
                return value;
            }
        }
    }
    ""
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    pub cwd: String,
    /// Empty when the command names none.
    pub manifest: String,
}

/// The directory and manifest path the command line names.
pub fn workspace_args(args: &[String], cwd: &str) -> Workspace {
    let style = Style::native();
    let dir = flag_value(args, &["-C"]);
    let base = if dir.is_empty() { cwd.to_string() } else { jspath::resolve(style, cwd, &[dir]) };
    let manifest = flag_value(args, &["--manifest-path"]);
    let manifest = if manifest.is_empty() { String::new() } else { jspath::resolve(style, &base, &[manifest]) };
    Workspace { cwd: base, manifest }
}

/// What Node's `error` reads for a program that did not run to an exit.
fn spawn_error(program: &str, ran: &Ran) -> Option<String> {
    let code = match ran.ending {
        Ending::Exited(_) => return None,
        Ending::TimedOut => "ETIMEDOUT",
        Ending::NotStarted(ErrorKind::NotFound) => "ENOENT",
        Ending::NotStarted(_) => "UNKNOWN",
    };
    Some(format!("Error: spawnSync {program} {code}"))
}

fn host_triple(cwd: &str, env: &Env) -> String {
    let ran = run_program(&Program { program: "rustc", args: &["-vV"], cwd, env, stdin: None, limit_ms: Some(RUSTC_TIMEOUT_MS) });
    if !ran.succeeded() {
        return String::new();
    }
    HOST_LINE.captures(&String::from_utf8_lossy(&ran.stdout)).map_or_else(String::new, |c| c[1].to_string())
}

fn run(cargo: &str, cwd: &str, extra: &[&str], env: &Env) -> Result<Value, String> {
    let mut args = vec!["metadata", "--offline", "--format-version", "1"];
    args.extend_from_slice(extra);
    let ran = run_program(&Program { program: cargo, args: &args, cwd, env, stdin: None, limit_ms: Some(METADATA_TIMEOUT_MS) });
    if !ran.succeeded() {
        let stderr = String::from_utf8_lossy(&ran.stderr).into_owned();
        let said = if stderr.is_empty() { spawn_error(cargo, &ran).unwrap_or_else(|| "no output".to_string()) } else { stderr };
        let line = said.split('\n').find(|l| !jstext::trim(l).is_empty()).unwrap_or("no output");
        return Err(line.to_string());
    }
    jsjson::parse(&String::from_utf8_lossy(&ran.stdout)).map_err(|_| "unparseable output".to_string())
}

/// The parsed document, else why there is none, read once an event for each workspace and `--target`: it takes seconds
/// and an agent's stop asks for every build the agent ran.
pub fn read_metadata(args: &[String], cwd: &str, cargo: &str, env: &Env) -> Arc<Result<Value, String>> {
    let at = workspace_args(args, cwd);
    let key = [cargo, cwd, &at.cwd, &at.manifest, flag_value(args, &["--target"])].join("\n");
    env.once("cargo-metadata", &key, |env| Arc::new(read_document(args, cwd, cargo, env)))
}

/// The command's `--target`, else the host triple; empty when neither is known.
fn platform_of(args: &[String], cwd: &str, env: &Env) -> String {
    let named = flag_value(args, &["--target"]);
    if named.is_empty() { host_triple(cwd, env) } else { named.to_string() }
}

/// The document filtered to the command's platform: the packages this build can compile.
pub fn read_platform_metadata(args: &[String], cwd: &str, cargo: &str, env: &Env) -> Option<Value> {
    let at = workspace_args(args, cwd);
    let triple = platform_of(args, cwd, env);
    if triple.is_empty() {
        return None;
    }
    let mut extra: Vec<&str> = if at.manifest.is_empty() { Vec::new() } else { vec!["--manifest-path", &at.manifest] };
    extra.extend_from_slice(&["--filter-platform", &triple]);
    run(cargo, &at.cwd, &extra, env).ok()
}

/// Read for every platform first, then filtered to the command's `--target` or the host triple.
fn read_document(args: &[String], cwd: &str, cargo: &str, env: &Env) -> Result<Value, String> {
    let at = workspace_args(args, cwd);
    let manifest: Vec<&str> = if at.manifest.is_empty() { Vec::new() } else { vec!["--manifest-path", &at.manifest] };
    let first = run(cargo, &at.cwd, &manifest, env);
    let Err(reason) = first else { return first };
    read_platform_metadata(args, cwd, cargo, env).ok_or_else(|| format!("cargo metadata failed in {}: {reason}", at.cwd))
}
