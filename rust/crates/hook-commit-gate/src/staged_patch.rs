//! A writer's own hunks of a file that also holds another's: staged with `git apply --cached` and committed bare with
//! `[staged-patch: <patch>]`, which passes only while the index holds exactly that patch (hooks/lib/commit-staged-patch.mjs).

use std::sync::LazyLock;

use kit_base::exec::git_try;
use kit_base::jspath::{resolve, Style};
use kit_base::local_path::is_local;
use kit_base::msys_path::msys_to_native;
use kit_base::Env;
use kit_shell::hits::git_calls::first_git_call;
use regex::Regex;

pub const ROUTE: [&str; 3] = [
    "A file of yours that also holds another writer's unstaged lines: a commit by path would take their lines too.",
    "Stage your hunks only (`git apply --cached <patch>`), then in a later call commit bare with [staged-patch: <patch>]",
    "in the message; it passes while the index holds exactly that patch.",
];

const INDEX_WRITERS: &[&str] = &["add", "stage", "rm", "mv", "apply", "reset", "restore", "update-index", "read-tree", "stash", "checkout"];
const MAX_SHOWN: usize = 10;

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static MARKER: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\[staged-patch:\s*([^\]\n]+?)\s*\]"));
static FILE_HEAD: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^diff --git "?a/.*?"? "?b/(.*?)"?$"#));

/// Each file of a unified diff and its changed lines in order; `None` for a binary change.
fn changes_of(diff: &str) -> Vec<(String, Vec<Option<String>>)> {
    let mut files: Vec<(String, Vec<Option<String>>)> = Vec::new();
    let mut in_hunk = false;
    for line in diff.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)) {
        if let Some(head) = FILE_HEAD.captures(line) {
            files.push((head[1].to_string(), Vec::new()));
            in_hunk = false;
            continue;
        }
        let Some((_, changes)) = files.last_mut() else { continue };
        if line.starts_with("@@") {
            in_hunk = true;
        } else if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
            changes.push(None);
        } else if (in_hunk && line.starts_with(['+', '-']))
            || (!in_hunk && ["new file mode ", "deleted file mode ", "old mode ", "new mode "].iter().any(|h| line.starts_with(h)))
        {
            changes.push(Some(line.to_string()));
        }
    }
    files
}

pub struct Staged<'a> {
    pub root: &'a str,
    pub cited: &'a str,
    pub command: &'a str,
    pub shell: &'a str,
    pub dir: &'a str,
    pub bare: bool,
    pub env: &'a Env,
}

/// `None` with no marker, `Some(Ok)` while the index holds exactly the patch, else why not.
pub fn verdict(staged: &Staged) -> Option<Result<(), String>> {
    let Staged { root, cited, command, shell, dir, bare, env } = *staged;
    let marker = MARKER.captures(cited)?;
    let refuse = |why: String| Some(Err(why));
    if !bare {
        return refuse("the commit must be bare: a path, -a or an unread call takes more than the staged hunks".into());
    }
    if first_git_call(command, INDEX_WRITERS, shell, dir, env).is_some() {
        return refuse("the same command changes the index after this check: stage in an earlier call".into());
    }
    let file = resolve(Style::native(), dir, &[&msys_to_native(&marker[1], env.is_windows(), &env.temp_dir())]);
    let Some(patch) = is_local(&file, Style::native()).then(|| std::fs::read(&file).ok()).flatten() else {
        return refuse(format!("the patch {} cannot be read", &marker[1]));
    };
    let patch = changes_of(&String::from_utf8_lossy(&patch));
    let flags = ["diff", "--cached", "--no-color", "--no-ext-diff", "--no-renames", "--src-prefix=a/", "--dst-prefix=b/"];
    let diff = git_try(&flags, root, env);
    if !diff.ok {
        return refuse(format!("git could not read the index ({}); run the commit again", diff.out.trim()));
    }
    let index = changes_of(&diff.out);
    if index.is_empty() {
        return refuse("nothing is staged".into());
    }
    let of = |list: &[(String, Vec<Option<String>>)], file: &str| {
        let lines: Vec<&Option<String>> = list.iter().filter(|(f, _)| f == file).flat_map(|(_, c)| c).collect();
        list.iter().any(|(f, _)| f == file).then(|| lines.into_iter().cloned().collect::<Vec<_>>())
    };
    let mut names: Vec<&String> = Vec::new();
    for (file, _) in index.iter().chain(&patch) {
        if !names.contains(&file) {
            names.push(file);
        }
    }
    let differing: Vec<&str> = names
        .into_iter()
        .filter(|file| match (of(&index, file), of(&patch, file)) {
            (Some(a), Some(b)) => a != b || a.iter().any(Option::is_none),
            _ => true,
        })
        .map(String::as_str)
        .take(MAX_SHOWN)
        .collect();
    if differing.is_empty() { Some(Ok(())) } else { refuse(format!("the index differs from the patch in: {}", differing.join(", "))) }
}
