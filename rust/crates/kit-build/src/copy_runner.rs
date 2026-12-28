//! On Windows a held `cargo test` or `cargo run` starts each built program as a copy, so another writer's relink of it is
//! never locked out. The copying is scripts/broker/test-exe-copy.mjs; this names it to cargo as the runner of its programs.

use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use regex::Regex;

use crate::command::{config_files, folders_above};
use crate::entry::Kit;
use crate::refusals::cargo_home;

const COPIED_SUBS: [&str; 2] = ["test", "run"];
static RUNNER_ENV: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^CARGO_TARGET_.+_RUNNER$").expect("fixed pattern"));
static RUNNER_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\brunner\b").expect("fixed pattern"));

/// Whether a cargo settings file names a runner; one that cannot be read may.
fn names_a_runner(file: &str) -> bool {
    match std::fs::read(file) {
        Ok(bytes) => RUNNER_KEY.is_match(&String::from_utf8_lossy(&bytes)),
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

fn is_configured(cwd: &str, env: &Env) -> bool {
    let mut folders: Vec<String> = folders_above(cwd).iter().map(|dir| jspath::join(Style::native(), &[dir, ".cargo"])).collect();
    folders.push(cargo_home(env));
    folders.iter().flat_map(|dir| config_files(dir)).any(|file| names_a_runner(&file))
}

/// `args` with the copying runner set; `None` when they stay as they are: off Windows, for a command that starts no built
/// program, or where the project names a runner of its own.
pub fn with_copy_runner(args: &[String], sub: &str, cwd: &str, env: &Env, kit: &Kit) -> Option<Vec<String>> {
    if !env.is_windows() || !COPIED_SUBS.contains(&sub) {
        return None;
    }
    let [node, script] = [kit.node.clone(), jspath::join(Style::native(), &[&kit.root, "scripts", "broker", "test-exe-copy.mjs"])].map(|path| path.replace('\\', "/"));
    let taken = env.iter().any(|(name, _)| RUNNER_ENV.is_match(name)) || args.iter().any(|arg| arg.to_lowercase().contains("runner"));
    if taken || node.is_empty() || node.contains('\'') || script.contains('\'') || is_configured(cwd, env) {
        return None;
    }
    let at = args.iter().position(|arg| !arg.starts_with('+')).unwrap_or(args.len());
    let mut out = args.to_vec();
    out.splice(at..at, ["--config".to_string(), format!("target.'cfg(windows)'.runner=['{node}','{script}']")]);
    Some(out)
}
