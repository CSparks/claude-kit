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

fn add(folders: &mut Vec<String>, more: Vec<String>) {
    for folder in more {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
}

/// Every folder the shell may be in at segment `upto`, and the one a reading that runs each `cd` in turn gives. A `cd`
/// in a pipeline or in the background moves no shell; one after `&&` or `||` may not have run.
fn folders(command: &str, start: &str, upto: Option<usize>, shell: &str, env: &Env) -> (Vec<String>, String) {
    let parts = segments(command, shell).parts;
    let upto = upto.unwrap_or(parts.len()).min(parts.len());
    let mut here = vec![start.to_string()];
    // Where the shell is when the `&&` chain so far stopped short.
    let mut stopped: Vec<String> = Vec::new();
    let mut moved = start.to_string();
    let mut made = HashSet::new();
    for (i, part) in parts.iter().enumerate().take(upto) {
        if part.after != "&&" {
            add(&mut here, std::mem::take(&mut stopped));
        }
        let text = js::trim(&part.text);
        made.extend(made_directories(text, &moved, env));
        let target = cd_directory(text, command, shell, env);
        if target.is_empty() {
            continue;
        }
        let enter = |from: &str| {
            let next = resolve(Style::native(), from, &[&target]);
            if is_directory(&next) || made.contains(&next) { next } else { from.to_string() }
        };
        moved = enter(&moved);
        let next_after = parts.get(i + 1).map_or("", |p| p.after);
        let piped = part.after == "|" || next_after == "|";
        if shell != "powershell" && (piped || next_after == "&") {
            continue;
        }
        let entered: Vec<String> = here.iter().map(|from| enter(from)).collect();
        if part.after == "||" || piped {
            add(&mut here, entered);
        } else {
            if part.after == "&&" {
                add(&mut stopped, std::mem::take(&mut here));
            }
            here = Vec::new();
            add(&mut here, entered);
        }
    }
    // Past the last segment there is nothing a stopped chain would still run.
    if parts.get(upto).is_some_and(|p| p.after != "&&") {
        add(&mut here, stopped);
    }
    (here, moved)
}

fn in_a_repo(folder: &str) -> bool {
    std::path::Path::new(folder).ancestors().any(|at| at.join(".git").exists())
}

/// Every folder the shell may be in at segment `upto`, for a caller that must judge each.
pub fn command_cwds(command: &str, start: &str, upto: Option<usize>, shell: &str, env: &Env) -> Vec<String> {
    folders(command, start, upto, shell, env).0
}

/// The directory after every `cd <dir>` segment naming an existing directory; `start` when none. With `upto` (a segment
/// index) only the segments before it count. Where it is not certain which folder the shell is in, a folder inside a
/// repository is answered, so the caller judges the command as inside it.
pub fn command_cwd(command: &str, start: &str, upto: Option<usize>, shell: &str, env: &Env) -> String {
    let (here, moved) = folders(command, start, upto, shell, env);
    let certain = here.len() == 1 && here[0] == moved;
    if certain || (here.contains(&moved) && in_a_repo(&moved)) {
        return moved;
    }
    let inside = here.iter().find(|folder| in_a_repo(folder)).cloned();
    inside.unwrap_or_else(|| if here.contains(&moved) { moved } else { here.into_iter().next().unwrap_or(moved) })
}
