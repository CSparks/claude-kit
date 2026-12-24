//! Whether a copy or move destination provably lands outside a repo.

use kit_base::jspath::{basename, dirname, join, realpath, resolve, Style};
use kit_base::Env;

use crate::shell_cwd::is_directory;
use crate::shell_segments::to_path;

/// The path with the realpath of its nearest existing ancestor, junctions and symlinks resolved; `path` is resolved
/// against `cwd`.
pub fn real_path(cwd: &str, path: &str) -> String {
    let style = Style::native();
    let full = resolve(style, cwd, &[path]);
    let mut head = full.clone();
    let mut tail: Vec<String> = Vec::new();
    while !std::path::Path::new(&head).exists() {
        let up = dirname(style, &head);
        if up == head {
            return full;
        }
        tail.push(basename(style, &head).to_string());
        head = up;
    }
    let real = realpath(&head).unwrap_or(head);
    let mut parts = vec![real.as_str()];
    parts.extend(tail.iter().rev().map(String::as_str));
    join(style, &parts)
}

/// True when the resolved `path` is neither `root` nor under it; Windows compares without case.
fn outside(root: &str, path: &str) -> bool {
    let style = Style::native();
    let fold = |p: &str| if style == Style::Win32 { p.to_lowercase() } else { p.to_string() };
    let (root, path) = (fold(root), fold(path));
    let root = root.trim_end_matches(style.sep());
    !path.strip_prefix(root).is_some_and(|rest| rest.is_empty() || rest.starts_with(style.sep()))
}

/// The destination is resolved against `cwd`; an existing directory is not outside proof (the file would land under it
/// by the source's name).
pub fn lands_outside_repo(destination: &str, root: &str, cwd: &str, env: &Env) -> bool {
    if destination.is_empty() || root.is_empty() {
        return false;
    }
    let absolute = resolve(Style::native(), cwd, &[&to_path(destination, env)]);
    !is_directory(&absolute) && outside(&real_path(cwd, root), &real_path(cwd, &absolute))
}
