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

pub fn configs(args: &[String]) -> Vec<&str> {
    let mut own = args.iter().take_while(|arg| *arg != "--");
    let mut values = Vec::new();
    while let Some(arg) = own.next() {
        if arg == "--config" {
            values.extend(own.next().map(String::as_str));
        } else if let Some(value) = arg.strip_prefix("--config=") {
            values.push(value);
        }
    }
    values
}

/// Workspace defaults are shared. A per-invocation target keeps an explicit job limit.
pub fn private_target(args: &[String], env: &Env, metadata_ok: bool) -> bool {
    !flag_value(args, &["--target-dir"]).is_empty() || env.non_empty("CARGO_TARGET_DIR").is_some()
        || (metadata_ok && (env.non_empty("CARGO_BUILD_TARGET_DIR").is_some()
            || configs(args).iter().any(|s| s.split_once('=').is_some_and(|(key, _)| key.trim() == "build.target-dir"))))
}

fn run(cargo: &str, cwd: &str, original: &[String], extra: &[&str], env: &Env) -> Result<Value, String> {
    let mut args = vec!["metadata", "--offline", "--format-version", "1"];
    for config in configs(original) {
        args.extend(["--config", config]);
    }
    // Metadata has no --target-dir. Cargo honors the equivalent environment setting.
    let target = flag_value(original, &["--target-dir"]);
    let mut env = env.clone();
    if !target.is_empty() {
        env.set("CARGO_TARGET_DIR", target);
    }
    args.extend_from_slice(extra);
    let ran = run_program(&Program { program: cargo, args: &args, cwd, env: &env, stdin: None, limit_ms: Some(METADATA_TIMEOUT_MS) });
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
    let key = serde_json::json!([cargo, cwd, at.cwd, at.manifest, flag_value(args, &["--target"]),
        flag_value(args, &["--target-dir"]), configs(args), env.get("CARGO_TARGET_DIR"),
        env.get("CARGO_BUILD_TARGET_DIR"), env.get("CARGO_BUILD_BUILD_DIR")]).to_string();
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
    run(cargo, &at.cwd, args, &extra, env).ok()
}

/// Read for every platform first, then filtered to the command's `--target` or the host triple.
fn read_document(args: &[String], cwd: &str, cargo: &str, env: &Env) -> Result<Value, String> {
    let at = workspace_args(args, cwd);
    let manifest: Vec<&str> = if at.manifest.is_empty() { Vec::new() } else { vec!["--manifest-path", &at.manifest] };
    let first = run(cargo, &at.cwd, args, &manifest, env);
    let Err(reason) = first else { return first };
    read_platform_metadata(args, cwd, cargo, env).ok_or_else(|| format!("cargo metadata failed in {}: {reason}", at.cwd))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_overrides_follow_cargo_and_do_not_share_cache_entries() {
        use std::fs;
        let root = std::env::temp_dir().join(format!("kit-output-{}", std::process::id()));
        fs::create_dir_all(root.join(".cargo")).unwrap();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/lib.rs"), "").unwrap();
        fs::write(root.join("Cargo.toml"), "[package]\nname='fixture'\nversion='0.1.0'\nedition='2021'\n[workspace]\n").unwrap();
        fs::write(root.join(".cargo/config.toml"), "[build]\ntarget-dir='shared'\n").unwrap();
        let mut base = Env::from_process();
        for key in ["CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR"] {
            base.remove(key);
        }
        let cwd = root.to_str().unwrap();
        let read = |env: &Env, args: &[&str], target: &str, build: &str| {
            let words = args.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            let doc = read_metadata(&words, cwd, "cargo", env);
            let doc = doc.as_ref().as_ref().unwrap();
            assert_eq!(private_target(&words, env, true), target != "shared");
            assert_eq!(doc["target_directory"], root.join(target).to_str().unwrap());
            assert_eq!(doc["build_directory"], root.join(build).to_str().unwrap());
        };
        let event = base.for_event();
        read(&event, &["check"], "shared", "shared");
        read(&event, &["check", "--config", "build.target-dir='private'", "--config=build.build-dir='objects'"], "private", "objects");
        read(&event, &["run", "--", "--config", "build.target-dir='ignored'"], "shared", "shared");
        for key in ["CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR"] {
            let mut env = base.for_event();
            env.set(key, "custom");
            read(&env, &["build"], "custom", "custom");
        }
        read(&event, &["build", "--target-dir", "explicit"], "explicit", "explicit");
        assert!(!private_target(&["--config=build.target-dir='private'".into()], &base, false));
        fs::remove_dir_all(root).unwrap();
    }
}
