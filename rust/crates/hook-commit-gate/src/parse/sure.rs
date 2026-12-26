//! Which paths a commit surely takes from the working tree (KIT-T2366). Anything not sure is compared with the index.

use kit_base::jspath::{resolve, Style};
use kit_base::msys_path::msys_to_native;
use kit_base::Env;
use kit_shell::folder_moves::{enters_directory, folders_per_segment, git_folders};
use kit_shell::shell_segments::{segments, shell_args};
use kit_store::frameworks::path_overlap::overlaps;

use super::{add_pathspecs, base_name, Add, WHOLE_TREE};
use crate::commits::Spec;

/// The options of an add that stages the whole of each path it names. Any other may stage nothing or part of a file.
const WHOLE_FILE_OPTIONS: &[&str] = &["-A", "--all", "-u", "--update", "-f", "--force", "--"];
/// The operators after which a command still runs in the order written.
const IN_ORDER: &[&str] = &["start", "&&", ";", "\n"];

/// The folder and arguments of a segment that is nothing but `git [-C dir] add ...`.
fn plain_add(text: &str, dir: &str, env: &Env) -> Option<(String, Vec<String>)> {
    if text.contains(['$', '`', '(', '{', '<', '>']) {
        return None;
    }
    let words = shell_args(text);
    let mut rest = words.split_first().filter(|(first, _)| base_name(first) == "git")?.1;
    let mut dir = dir.to_string();
    while let [flag, folder, after @ ..] = rest {
        if flag != "-C" {
            break;
        }
        dir = resolve(Style::native(), &dir, &[&msys_to_native(folder, env.is_windows(), &env.temp_dir())]);
        rest = after;
    }
    let (sub, args) = rest.split_first()?;
    let whole = args.iter().all(|word| !word.starts_with('-') || WHOLE_FILE_OPTIONS.contains(&word.as_str()));
    (matches!(sub.as_str(), "add" | "stage") && whole).then(|| (dir, args.to_vec()))
}

fn is_commit(text: &str) -> bool {
    let words = shell_args(text);
    words.iter().position(|word| base_name(word) == "git").is_some_and(|at| words[at..].iter().any(|word| word == "commit"))
}

/// What the adds joined by `&&` straight before the command's one commit name. Empty when the order is not sure: two
/// commits, a pipe, an `||`, a background job or quoting that cannot be read.
pub fn sure_adds(command: &str, shell: &str, start: &str, env: &Env) -> Vec<Add> {
    let read = segments(command, shell);
    if read.ambiguous() {
        return Vec::new();
    }
    let commits: Vec<usize> = read.parts.iter().enumerate().filter(|(_, part)| is_commit(&part.text)).map(|(at, _)| at).collect();
    let [commit] = commits[..] else { return Vec::new() };
    if read.parts[..=commit].iter().any(|part| !IN_ORDER.contains(&part.after)) {
        return Vec::new();
    }
    let folders = folders_per_segment(command, &read.parts, start, shell, env, &enters_directory);
    let folders: Vec<Vec<String>> = folders.into_iter().map(git_folders).collect();
    let mut found = Vec::new();
    for at in (0..commit).rev() {
        let [dir] = folders[at].as_slice() else { break };
        let is_joined = read.parts[at + 1].after == "&&";
        let Some((dir, args)) = plain_add(&read.parts[at].text, dir, env).filter(|_| is_joined) else { break };
        found.extend(add_pathspecs(&args).into_iter().map(|path| Add { dir: dir.clone(), path }));
    }
    found
}

/// True when the commit surely takes the working file of `file`: it names paths or takes all, or `sure` staged it.
pub fn takes_worktree(spec: &Spec, sure: &[String], file: &str) -> bool {
    match spec {
        Spec::Paths(_) | Spec::All => true,
        Spec::Staged => sure.iter().any(|add| add == WHOLE_TREE) || overlaps(sure, &[file]),
        Spec::Untold | Spec::Unread => false,
    }
}
