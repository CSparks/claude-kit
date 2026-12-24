//! The directory a Bash or PowerShell command line acts in, by following its `cd` segments.

use std::collections::HashSet;

use kit_base::jspath::{resolve, Style};
use kit_base::Env;
use serde_json::Value;

use crate::js;
use crate::shell_segments::{cd_target, segments, shell_args, to_path};
use crate::temp_variables::expand_temp_variable;

pub fn is_directory(path: &str) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_dir())
}

/// The directory a `cd` segment names, its leading OS temp variable read the way a write's path is.
fn cd_directory(text: &str, command: &str, shell: &str, env: &Env) -> String {
    let target = cd_target(text, env);
    if target.is_empty() { target } else { expand_temp_variable(&target, command, shell, env) }
}

/// The directories a `mkdir [-p] dir...` segment makes; a later `cd` into one follows it before it exists.
fn made_directories(text: &str, cwd: &str, env: &Env) -> Vec<String> {
    let args = shell_args(text);
    match args.split_first() {
        Some((tool, rest)) if tool.eq_ignore_ascii_case("mkdir") || tool.eq_ignore_ascii_case("md") => rest
            .iter()
            .filter(|a| !a.starts_with('-'))
            .map(|a| resolve(Style::native(), cwd, &[&to_path(a, env)]))
            .collect(),
        _ => Vec::new(),
    }
}

/// Where a shell tool call starts: the payload's `cwd` when it names a directory, else `fallback`, the hook's own.
pub fn payload_start_dir<'a>(payload: &'a Value, fallback: &'a str) -> &'a str {
    payload.get("cwd").and_then(Value::as_str).filter(|cwd| !cwd.is_empty() && is_directory(cwd)).unwrap_or(fallback)
}

/// The first `cd` target before segment `index` that names no directory (and no earlier `mkdir` makes), or empty. Only
/// for a block message.
pub fn missing_cd(command: &str, index: usize, start: &str, shell: &str, env: &Env) -> String {
    let mut cwd = start.to_string();
    let mut made = HashSet::new();
    for part in segments(command, shell).parts.iter().take(index) {
        let text = js::trim(&part.text);
        made.extend(made_directories(text, &cwd, env));
        let target = cd_directory(text, command, shell, env);
        if target.is_empty() {
            continue;
        }
        let next = resolve(Style::native(), &cwd, &[&target]);
        if is_directory(&next) || made.contains(&next) {
            cwd = next;
        } else {
            return next;
        }
    }
    String::new()
}

/// The directory after every `cd <dir>` segment naming an existing directory; `start` when none. With `upto` (a segment
/// index) only the segments before it count.
pub fn command_cwd(command: &str, start: &str, upto: Option<usize>, shell: &str, env: &Env) -> String {
    let mut cwd = start.to_string();
    let mut made = HashSet::new();
    for part in segments(command, shell).parts.iter().take(upto.unwrap_or(usize::MAX)) {
        let text = js::trim(&part.text);
        made.extend(made_directories(text, &cwd, env));
        let target = cd_directory(text, command, shell, env);
        if target.is_empty() {
            continue;
        }
        let next = resolve(Style::native(), &cwd, &[&target]);
        if is_directory(&next) || made.contains(&next) {
            cwd = next;
        }
    }
    cwd
}
