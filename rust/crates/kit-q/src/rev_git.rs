//! Read-only questions to git about a revision (scripts/q-rev-git.mjs): nothing is checked out and no index is written.

use std::collections::HashMap;

use kit_base::{jspath, Env};

use crate::ctx::{dirname, exists};
use crate::index::git::{output, output_text};

/// The top of the work tree that holds `dir`, or its nearest existing parent.
pub fn repo_top(dir: &str, env: &Env) -> Option<String> {
    let mut at = dir.to_string();
    while !exists(&at) && dirname(&at) != at {
        at = dirname(&at);
    }
    output_text(&at, &["rev-parse", "--show-toplevel"], env).map(|out| jspath::slashed(out.trim()))
}

/// The commit `rev` names; one that starts with a dash is no revision.
pub fn resolve_rev(top: &str, rev: &str, env: &Env) -> Option<String> {
    if rev.is_empty() || rev.starts_with('-') {
        return None;
    }
    output_text(top, &["rev-parse", "--verify", "--quiet", &format!("{rev}^{{commit}}")], env).map(|out| out.trim().to_string())
}

/// The files of a commit with their sizes, at or under the paths of `specs` when it names any.
pub fn list_tree(top: &str, commit: &str, specs: &[String], env: &Env) -> Vec<(String, u64)> {
    let paths: Vec<&str> = specs.iter().map(|spec| spec.trim_end_matches('/')).filter(|spec| !spec.is_empty()).collect();
    let mut args = vec!["ls-tree", "-r", "-l", "-z", commit];
    if !paths.is_empty() {
        args.push("--");
        args.extend(paths);
    }
    let out = output_text(top, &args, env).unwrap_or_default();
    // `<mode> <type> <id> <size>`, a tab, the path.
    let file = |entry: &str| {
        let (facts, path) = entry.split_once('\t')?;
        let mut facts = facts.split(' ').filter(|fact| !fact.is_empty()).skip(1);
        let is_file = facts.next() == Some("blob");
        let size = facts.nth(1).and_then(|size| size.parse().ok());
        is_file.then(|| (path.to_string(), size.unwrap_or(0)))
    };
    out.split('\0').filter_map(file).collect()
}

/// The content of each path the commit has.
pub fn read_blobs(top: &str, commit: &str, paths: &[String], env: &Env) -> HashMap<String, Vec<u8>> {
    let wanted: Vec<&String> = paths.iter().filter(|path| !path.contains('\n')).collect();
    let mut found = HashMap::new();
    if wanted.is_empty() {
        return found;
    }
    let input: String = wanted.iter().map(|path| format!("{commit}:{path}\n")).collect();
    let Some(out) = output(top, &["cat-file", "--batch"], Some(input.as_bytes()), env) else { return found };
    let mut rest = out.as_slice();
    // For each path `<id> <type> <size>`, a newline, the content and a newline, or one line that says it is missing.
    for path in wanted {
        let Some(end) = rest.iter().position(|byte| *byte == b'\n') else { break };
        let header = String::from_utf8_lossy(&rest[..end]).into_owned();
        rest = &rest[end + 1..];
        let mut facts = header.split(' ').skip(1);
        if facts.next() != Some("blob") {
            continue;
        }
        let size = facts.next().and_then(|size| size.parse::<usize>().ok()).unwrap_or(0).min(rest.len());
        found.insert(path.clone(), rest[..size].to_vec());
        rest = rest.get(size + 1..).unwrap_or_default();
    }
    found
}
