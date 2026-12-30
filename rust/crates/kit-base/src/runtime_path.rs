//! Where the published copy of the kit is.

use crate::env::Env;
use crate::jspath::{self, Style};

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// True for the folder name of a published copy: the short or full commit sha it was exported from.
pub fn is_sealed_copy_name(name: &str) -> bool {
    (7..=40).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn runtime_root(env: &Env) -> String {
    if let Some(root) = env.non_empty("CLAUDE_KIT_RUNTIME") {
        return root.to_string();
    }
    let home = match env.non_empty("CLAUDE_HOME") {
        Some(home) => home.to_string(),
        None => join(&[&env.home_dir(), ".claude"]),
    };
    join(&[&home, "claude-kit-runtime"])
}

/// The link to the published copy in use.
const CURRENT: &str = "current";

/// `<runtime>/current` when a published copy is there, else "".
pub fn runtime_current(env: &Env) -> String {
    let current = join(&[&runtime_root(env), CURRENT]);
    let probe = join(&[&current, "scripts", "q.mjs"]);
    if std::path::Path::new(&probe).exists() { current } else { String::new() }
}

/// True when `dir` lies in a published copy, named by its commit or by the link to it. Its `.ai` is a snapshot.
pub fn is_sealed_runtime(dir: &str, cwd: &str, env: &Env) -> bool {
    let style = Style::native();
    let base = jspath::resolve(style, cwd, &[&runtime_root(env)]).to_lowercase() + &style.sep().to_string();
    let here = jspath::resolve(style, cwd, &[dir]).to_lowercase();
    let is_copy = |name: &str| name == CURRENT || is_sealed_copy_name(name);
    here.strip_prefix(&base).is_some_and(|rest| is_copy(rest.split(style.sep()).next().unwrap_or("")))
}
