//! Which files move-lines may read lines from and write lines into (scripts/move-lines/guard.mjs): the source and every
//! dest inside the git root of the cwd by real path, a hand-authored source path, no link on the way, and no hook,
//! config or settings file. The source is tracked by git, or holds exactly what an Edit or Write tool left.

use std::path::Path;

use kit_base::exec::git_try;
use kit_base::jspath::{basename, dirname, is_absolute, join, realpath, resolve, Style};
use kit_store::kit_checkout::is_kit_checkout;
use kit_store::tool_writes::{hash_of, tool_write_proves};

use super::kit_led::KitCall;
use crate::source_path::{is_source_path, slashed};

const PROTECTED_DIRS: [&str; 5] = [".claude/", ".claude-plugin/", ".githooks/", ".husky/", ".ai/"];
const KIT_HOOKS_DIR: &str = "hooks/";

/// `path.relative` for two absolute paths; Windows compares without case.
pub fn relative(from: &str, to: &str) -> String {
    let style = Style::native();
    let (from, to) = (resolve(style, from, &[]), resolve(style, to, &[]));
    let parts = |p: &str| p.split(style.sep()).filter(|s| !s.is_empty()).map(str::to_string).collect::<Vec<_>>();
    let same = |a: &String, b: &String| {
        if style == Style::Win32 { a.to_lowercase() == b.to_lowercase() } else { a == b }
    };
    let (a, b) = (parts(&from), parts(&to));
    let common = a.iter().zip(&b).take_while(|(x, y)| same(x, y)).count();
    if common == 0 && style == Style::Win32 {
        return to;
    }
    let mut out = vec!["..".to_string(); a.len() - common];
    out.extend_from_slice(&b[common..]);
    out.join(&style.sep().to_string())
}

pub fn inside(root: &str, path: &str) -> bool {
    let rel = relative(root, path);
    !rel.starts_with("..") && !is_absolute(Style::native(), &rel)
}

/// The real path of `path`, whether or not it exists yet: its nearest existing ancestor made real, the rest appended.
pub fn real_target(path: &str) -> Option<String> {
    let style = Style::native();
    let mut head = path.to_string();
    let mut tail: Vec<String> = Vec::new();
    while !Path::new(&head).exists() && dirname(style, &head) != head {
        tail.push(basename(style, &head).to_string());
        head = dirname(style, &head);
    }
    let real = realpath(&head)?;
    let mut parts = vec![real.as_str()];
    parts.extend(tail.iter().rev().map(String::as_str));
    Some(join(style, &parts))
}

/// The symlink or junction between `path` and the repo root, the path itself included.
pub fn link_on_the_way(path: &str, real_root: &str) -> Option<String> {
    let mut p = path.to_string();
    loop {
        let parent = dirname(Style::native(), &p);
        if std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()) {
            return Some(p);
        }
        if realpath(&p).as_deref() == Some(real_root) || parent == p {
            return None;
        }
        p = parent;
    }
}

pub fn protected_problem(rel: &str, real_root: &str, real: &str, kit_root: &str) -> Option<&'static str> {
    let lower = rel.to_ascii_lowercase();
    let hooks_of_kit = is_kit_checkout(Path::new(real_root)) && rel.starts_with(KIT_HOOKS_DIR);
    let install_hooks = realpath(&join(Style::native(), &[kit_root, "hooks"]));
    let protected = PROTECTED_DIRS.iter().any(|d| lower.starts_with(d))
        || hooks_of_kit
        || install_hooks.is_some_and(|hooks| inside(&hooks, real));
    protected.then_some("a hook, config or settings file of the kit or the project")
}

fn writable_problem(path: &str, real_root: &str, call: &KitCall) -> Option<String> {
    let Some(real) = real_target(path).filter(|real| inside(real_root, real)) else {
        return Some(format!("{path} is outside the git root {real_root}"));
    };
    let rel = slashed(&relative(real_root, &real));
    if !is_source_path(&rel, call.env) {
        return Some(format!(
            "{path} is not a hand-authored source path (a source extension outside build output, .git and temp)"
        ));
    }
    if let Some(link) = link_on_the_way(path, real_root) {
        return Some(format!("{link} is a symlink: name the real file"));
    }
    protected_problem(&rel, real_root, &real, call.kit_root)
        .map(|reason| format!("{path} is {reason}: change it with Edit or Write"))
}

fn source_problem(source: &str, real_root: &str, call: &KitCall) -> String {
    let Some(real) = realpath(source) else { return format!("{source} does not exist") };
    let rel = slashed(&relative(real_root, &real));
    if git_try(&["ls-files", "--error-unmatch", "--", &rel], real_root, call.env).ok {
        return String::new();
    }
    // Content that cannot be read proves nothing (the JavaScript throws, and the caller reports the throw).
    let proven = std::fs::read(&real)
        .is_ok_and(|data| tool_write_proves(call.turns, real_root, &rel, 0, &[hash_of(&data)], "", false));
    if proven {
        return String::new();
    }
    format!("{source} is neither tracked by git nor a file an Edit or Write tool left as it is: commit it, or save it with Write first")
}

fn git_root_of(call: &KitCall) -> Option<String> {
    let top = git_try(&["rev-parse", "--show-toplevel"], call.cwd, call.env);
    if top.ok { realpath(crate::js::trim(&top.out)) } else { None }
}

/// Empty when the move is allowed, else the first reason it is not. `source` and `dests` are absolute.
pub fn move_lines_problem(source: &str, dests: &[String], call: &KitCall) -> String {
    let Some(real_root) = git_root_of(call) else { return format!("{} is not inside a git repository", call.cwd) };
    std::iter::once(source)
        .chain(dests.iter().map(String::as_str))
        .find_map(|path| writable_problem(path, &real_root, call))
        .unwrap_or_else(|| source_problem(source, &real_root, call))
}
