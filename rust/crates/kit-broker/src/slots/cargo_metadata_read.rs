//! The `cargo metadata` document of the workspace a cargo command line builds (scripts/broker/cargo-metadata-read.mjs).

use std::sync::LazyLock;
use std::time::Duration;

use kit_base::jspath::{self, Style};
use kit_base::{jsjson, jstext, Env};
use kit_shell::js::SPACE_CLASS;
use regex::Regex;
use serde_json::Value;

use super::spawn::spawn;

const METADATA_TIMEOUT: Duration = Duration::from_millis(20_000);
const RUSTC_TIMEOUT: Duration = Duration::from_millis(10_000);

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

fn host_triple(cwd: &str, env: &Env) -> String {
    let ran = spawn("rustc", &["-vV"], cwd, env, Some(RUSTC_TIMEOUT));
    if ran.status != Some(0) {
        return String::new();
    }
    HOST_LINE.captures(&String::from_utf8_lossy(&ran.stdout)).map_or_else(String::new, |c| c[1].to_string())
}

fn run(cargo: &str, cwd: &str, extra: &[&str], env: &Env) -> Result<Value, String> {
    let mut args = vec!["metadata", "--offline", "--format-version", "1"];
    args.extend_from_slice(extra);
    let ran = spawn(cargo, &args, cwd, env, Some(METADATA_TIMEOUT));
    if ran.status != Some(0) {
        let stderr = String::from_utf8_lossy(&ran.stderr).into_owned();
        let said = if stderr.is_empty() { ran.error.unwrap_or_else(|| "no output".to_string()) } else { stderr };
        let line = said.split('\n').find(|l| !jstext::trim(l).is_empty()).unwrap_or("no output");
        return Err(line.to_string());
    }
    jsjson::parse(&String::from_utf8_lossy(&ran.stdout)).map_err(|_| "unparseable output".to_string())
}

/// The parsed document, else why there is none. It is read for every platform first, then filtered to the command's
/// `--target` or the host triple.
pub fn read_metadata(args: &[String], cwd: &str, cargo: &str, env: &Env) -> Result<Value, String> {
    let at = workspace_args(args, cwd);
    let manifest: Vec<&str> = if at.manifest.is_empty() { Vec::new() } else { vec!["--manifest-path", &at.manifest] };
    let first = run(cargo, &at.cwd, &manifest, env);
    let Err(reason) = first else { return first };
    let mut triple = flag_value(args, &["--target"]).to_string();
    if triple.is_empty() {
        triple = host_triple(cwd, env);
    }
    if !triple.is_empty() {
        let mut filtered = manifest.clone();
        filtered.extend_from_slice(&["--filter-platform", &triple]);
        if let Ok(meta) = run(cargo, &at.cwd, &filtered, env) {
            return Ok(meta);
        }
    }
    Err(format!("cargo metadata failed in {}: {reason}", at.cwd))
}
