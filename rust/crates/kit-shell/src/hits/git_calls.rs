//! The git calls a shell command line makes, found by parsing the line, never by matching its text: every call in order,
//! past wrappers and env assignments, global options, and inside the commands a call runs.

use std::borrow::Cow;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use regex::Regex;

use crate::command_lead::{lead_index, WalkOptions};
use crate::git_subcommand::{git_command, GitOption};
use crate::folder_moves::{enters_directory, folders_per_segment, git_folders, is_move};
use crate::js;
use crate::deeper_commands::{inner_runs, joined_lines, Deeper};
use crate::lead_command_walk::{cleaned, command_tokens};
use crate::shell_segments::{blind_segments, dequoted, segments, to_path};

const DIR_FLAG: &str = "-C";
const COMMIT: &str = "commit";
const GIT: &str = "git";

static LEGACY_COMMIT: LazyLock<Regex> = LazyLock::new(|| {
    let s = js::SPACE_CLASS;
    // The word ends there: `commit-tree` and `commit-graph` commit nothing from the index.
    let source = format!(
        r#"(?-u:\b)git[{s}]+(?:-C[{s}]+(?:"[^"]+"|'[^']+'|[^{s}]+)[{s}]+|--?[^{s}]+[{s}]+)*commit(?:[^A-Za-z0-9_-]|$)"#
    );
    Regex::new(&source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitCall {
    /// The lower-case subcommand.
    pub sub: String,
    /// The words after it, quotes removed.
    pub args: Vec<String>,
    /// The same words as typed, quotes and grouping kept.
    pub typed: Vec<String>,
    /// The global options given.
    pub options: Vec<GitOption>,
    /// The directory the call acts in: where the folder moves before it lead, then each `-C` in turn. A call whose
    /// folder cannot be told is given once for each folder ([`crate::folder_moves`]), the moved-to one first.
    pub dir: String,
    /// A `cd` segment or a `-C` option names the directory.
    pub explicit_dir: bool,
    /// The line moves to a folder it does not name, so `dir` is only the one it left.
    pub is_elsewhere: bool,
    /// The call before this one again, in another folder it may act in.
    pub same_call: bool,
    /// Known by its words alone, no argument read: a line whose quoting cannot be trusted that reads as a commit, or a
    /// call that stands deeper than is read.
    pub unparsed: bool,
}

impl GitCall {
    fn unread(sub: &str, cwd: &str) -> GitCall {
        GitCall {
            sub: sub.to_string(),
            args: Vec::new(),
            typed: Vec::new(),
            options: Vec::new(),
            dir: cwd.to_string(),
            explicit_dir: false,
            is_elsewhere: false,
            same_call: false,
            unparsed: true,
        }
    }
}

/// The calls read, and what stands deeper than is read.
#[derive(Clone, Debug, Default)]
pub struct GitCalls {
    pub calls: Vec<GitCall>,
    pub deeper: Deeper,
}

impl GitCalls {
    /// Whether the line may run `git <sub>`, at whatever depth.
    pub fn may_run(&self, sub: &str) -> bool {
        self.calls.iter().any(|call| call.sub == sub) || self.deeper.names(&[(GIT, &[sub])])
    }
}

fn is_git(name: &str, _: &[String]) -> bool {
    name.eq_ignore_ascii_case("git")
}

/// The words of a segment without quotes and grouping, and the same words as typed.
fn words_of(text: &str) -> (Vec<String>, Vec<String>) {
    let mut typed = command_tokens(text);
    typed.retain(|word| !cleaned(std::slice::from_ref(word)).is_empty());
    (cleaned(&typed).iter().map(|w| dequoted(w)).collect(), typed)
}

fn resolve(dir: &str, path: &str, env: &Env) -> String {
    jspath::resolve(Style::native(), dir, &[&to_path(path, env)])
}

/// `again`: this text was read once already, in another folder it may run in.
fn collect(text: &str, shell: &str, cwd: &str, again: bool, depth: usize, env: &Env, found: &mut GitCalls) {
    let read = segments(text, shell);
    let whole = if read.ambiguous() { Cow::Owned(joined_lines(text, shell)) } else { Cow::Borrowed(text) };
    let text = whole.as_ref();
    let parts = if read.ambiguous() { blind_segments(text) } else { read.parts };
    let folders = folders_per_segment(text, &parts, cwd, shell, env, &enters_directory);
    let mut moved = false;
    for (segment, folders) in parts.iter().zip(folders) {
        let (words, typed) = words_of(&segment.text);
        let is_unknown = folders.first().is_some_and(Option::is_none);
        let dirs = git_folders(folders);
        if let Some(at) = lead_index(&words, is_git, &WalkOptions::default()) {
            let call = git_command(&words[at + 1..]);
            let named = call.options.iter().any(|o| o.flag == DIR_FLAG);
            for (at, dir) in dirs.iter().enumerate() {
                let acts_in = call.options.iter().filter(|o| o.flag == DIR_FLAG).fold(dir.clone(), |dir, o| resolve(&dir, &o.value, env));
                found.calls.push(GitCall {
                    sub: call.sub.clone(),
                    args: call.args.clone(),
                    typed: typed[typed.len() - call.args.len()..].to_vec(),
                    options: call.options.clone(),
                    explicit_dir: moved || named,
                    dir: acts_in,
                    is_elsewhere: is_unknown && !named,
                    same_call: again || at > 0,
                    unparsed: false,
                });
            }
        } else if lead_index(&words, |name, _| is_move(name), &WalkOptions::default()).is_some() {
            moved = true;
        }
        let inner = inner_runs(&segment.text, shell, depth);
        found.deeper.add(inner.deeper);
        for run in inner.runs {
            for (at, dir) in dirs.iter().enumerate() {
                collect(&run.text, run.shell, dir, again || at > 0, depth + 1, env, found);
            }
        }
    }
}

pub fn git_calls(command: &str, shell: &str, cwd: &str, env: &Env) -> GitCalls {
    let mut found = GitCalls::default();
    collect(command, shell, cwd, false, 0, env, &mut found);
    found
}

/// The first call whose subcommand is one of `subs`; one that stands deeper than is read is `unparsed`.
pub fn first_git_call(command: &str, subs: &[&str], shell: &str, cwd: &str, env: &Env) -> Option<GitCall> {
    let GitCalls { calls, deeper } = git_calls(command, shell, cwd, env);
    let hidden = || subs.iter().find(|sub| deeper.names(&[(GIT, &[sub])])).map(|sub| GitCall::unread(sub, cwd));
    calls.into_iter().find(|call| subs.contains(&call.sub.as_str())).or_else(hidden)
}

/// Every `git commit`, once each in the first folder it may act in. An untrusted line the legacy pattern reads as a commit
/// yields an `unparsed` call, and so does a commit that stands deeper than is read.
pub fn commit_calls(command: &str, shell: &str, cwd: &str, env: &Env) -> Vec<GitCall> {
    let GitCalls { calls: mut found, deeper } = git_calls(command, shell, cwd, env);
    found.retain(|call| call.sub == COMMIT && !call.same_call);
    let is_doubted = || found.is_empty() && segments(command, shell).ambiguous() && LEGACY_COMMIT.is_match(&joined_lines(command, shell));
    if deeper.names(&[(GIT, &[COMMIT])]) || is_doubted() {
        found.push(GitCall::unread(COMMIT, cwd));
    }
    found
}

/// The first of [`commit_calls`].
pub fn commit_call(command: &str, shell: &str, cwd: &str, env: &Env) -> Option<GitCall> {
    commit_calls(command, shell, cwd, env).into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_that_cannot_be_cut_reads_as_a_commit_only_for_that_word() {
        let env = Env::default();
        let calls = |command: &str| commit_calls(command, "bash", "/r", &env).len();
        let plumbing = r#"T=$(git merge-tree --write-tree a HEAD) && M=$(git commit-tree "$T" -p a -m "x") && git push o $M:main"#;
        assert_eq!(calls(plumbing), 0);
        let refused = r#"cd /r && set -o pipefail; TREE=$(git merge-tree --write-tree origin/main HEAD) && [ "$(echo "$TREE" | wc -l)" = 1 ] && M=$(git commit-tree "$TREE" -p origin/main -p HEAD -m "Merge main into the sculpt bake's segment skip (part of RDG-T228)" -m "Co-Authored-By: X <a@b.c>") && echo "merge $M" && git diff --stat origin/main $M | tail -6 && git push origin $M:refs/heads/main 2>&1 | tail -25; echo "exit=$?""#;
        assert_eq!(calls(refused), 0);
        assert_eq!(calls(r#"git commit-graph write && echo "$(date)""#), 0);
        assert_eq!(calls(r#"M=$(git commit -m x) && echo "$M""#), 1);
        assert_eq!(calls(r#"echo "$(git commit)""#), 1);
    }
}
