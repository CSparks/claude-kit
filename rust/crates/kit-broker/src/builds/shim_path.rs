//! Finding the real build tool behind the build shims (scripts/broker/shim-path.mjs). The depth mark the shims pass to
//! their children is read only by the build runner, which stays JavaScript.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::Env;

const SHIM_FOLDER_END: &str = "/bin/build-shims";
const CARGO_HOME_BIN: &str = "bin";

fn style(env: &Env) -> Style {
    if env.is_windows() { Style::Win32 } else { Style::Posix }
}

/// The real path, else the resolved one.
fn real(env: &Env, cwd: &str, path: &str) -> String {
    let full = jspath::resolve(style(env), cwd, &[path]);
    jspath::realpath(&full).unwrap_or(full)
}

fn normal(env: &Env, cwd: &str, path: &str) -> String {
    jspath::slashed(&real(env, cwd, path)).trim_end_matches('/').to_lowercase()
}

/// True for any `bin/build-shims` folder (any runtime version or checkout, however spelled) and for `own_shim_dir`.
pub fn is_shim_folder(dir: &str, own_shim_dir: Option<&str>, env: &Env, cwd: &str) -> bool {
    let folder = normal(env, cwd, dir);
    folder.ends_with(SHIM_FOLDER_END) || own_shim_dir.filter(|own| !own.is_empty()).is_some_and(|own| folder == normal(env, cwd, own))
}

fn in_folder(dir: &str, tool: &str, own_shim_dir: Option<&str>, env: &Env, cwd: &str) -> Option<String> {
    let extensions: &[&str] = if env.is_windows() { &[".exe", ".cmd", ".bat"] } else { &[""] };
    extensions.iter().find_map(|ext| {
        let file = jspath::join(style(env), &[dir, &format!("{tool}{ext}")]);
        if !Path::new(&jspath::resolve(style(env), cwd, &[&file])).exists() {
            return None;
        }
        let holder = jspath::dirname(style(env), &real(env, cwd, &file));
        (!is_shim_folder(&holder, own_shim_dir, env, cwd)).then_some(file)
    })
}

/// The real `tool`'s path: looked for on PATH outside every shim folder, then in cargo's own home.
pub fn find_real(tool: &str, env: &Env, own_shim_dir: Option<&str>, cwd: &str) -> Option<String> {
    let search = env.iter().find(|(name, _)| name.eq_ignore_ascii_case("path")).map_or("", |(_, value)| value);
    let delimiter = if env.is_windows() { ';' } else { ':' };
    for dir in search.split(delimiter).filter(|dir| !dir.is_empty()) {
        if is_shim_folder(dir, own_shim_dir, env, cwd) {
            continue;
        }
        if let Some(file) = in_folder(dir, tool, own_shim_dir, env, cwd) {
            return Some(file);
        }
    }
    let cargo_home = env.non_empty("CARGO_HOME").map(str::to_string).or_else(|| {
        let home = env.non_empty("USERPROFILE").or_else(|| env.non_empty("HOME"))?;
        Some(jspath::join(style(env), &[home, ".cargo"]))
    })?;
    in_folder(&jspath::join(style(env), &[&cargo_home, CARGO_HOME_BIN]), tool, own_shim_dir, env, cwd)
}

#[cfg(test)]
#[path = "shim_path_tests.rs"]
mod tests;
