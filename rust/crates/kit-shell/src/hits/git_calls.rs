//! The git calls a shell command line makes, found by parsing the line, never by matching its text: every call in order,
//! past wrappers and env assignments, global options, and inside the commands a call runs.

use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use regex::Regex;

use crate::command_lead::{lead_index, WalkOptions};
use crate::git_subcommand::{git_command, GitOption};
use crate::folder_moves::{enters_directory, folders_per_segment, is_move};
use crate::js;
use crate::lead_command_walk::{cleaned, command_runs, command_tokens, MAX_NESTING};
use crate::shell_segments::{blind_segments, dequoted, segments, to_path};

const DIR_FLAG: &str = "-C";
const COMMIT: &str = "commit";

static LEGACY_COMMIT: LazyLock<Regex> = LazyLock::new(|| {
    let s = js::SPACE_CLASS;
    let source = format!(
        r#"(?-u:\b)git[{s}]+(?:-C[{s}]+(?:"[^"]+"|'[^']+'|[^{s}]+)[{s}]+|--?[^{s}]+[{s}]+)*commit(?-u:\b)"#
    );
    Regex::new(&source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitCall {
    /// The lower-case subcommand.
    pub sub: String,
    /// The words after it, quotes removed.
    pub args: Vec<String>,
    /// The global options given.
    pub options: Vec<GitOption>,
    /// The directory the call acts in: where the folder moves before it lead, then each `-C` in turn. A call whose
    /// folder cannot be told is given once for each folder ([`crate::folder_moves`]), the moved-to one first.
    pub dir: String,
    /// A `cd` segment or a `-C` option names the directory.
    pub explicit_dir: bool,
    /// A line whose quoting cannot be trusted that reads as a commit.
    pub unparsed: bool,
}

fn is_git(name: &str, _: &[String]) -> bool {
    name.eq_ignore_ascii_case("git")
}

fn words_of(text: &str) -> Vec<String> {
    cleaned(&command_tokens(text)).iter().map(|w| dequoted(w)).collect()
}

fn resolve(dir: &str, path: &str, env: &Env) -> String {
    jspath::resolve(Style::native(), dir, &[&to_path(path, env)])
}

fn collect(text: &str, shell: &str, cwd: &str, depth: usize, env: &Env, found: &mut Vec<GitCall>) {
    let read = segments(text, shell);
    let parts = if read.ambiguous() { blind_segments(text) } else { read.parts };
    let folders = folders_per_segment(text, &parts, cwd, shell, env, &enters_directory);
    let mut moved = false;
    for (segment, folders) in parts.iter().zip(folders) {
        let words = words_of(&segment.text);
        let mut dirs: Vec<String> = folders.into_iter().flatten().collect();
        // Git can run in no folder that is not there, so such a one is judged only when no other is left.
        if dirs.iter().any(|dir| enters_directory(dir)) {
            dirs.retain(|dir| enters_directory(dir));
        }
        if let Some(at) = lead_index(&words, is_git, &WalkOptions::default()) {
            let call = git_command(&words[at + 1..]);
            let named = call.options.iter().any(|o| o.flag == DIR_FLAG);
            for dir in &dirs {
                let acts_in = call.options.iter().filter(|o| o.flag == DIR_FLAG).fold(dir.clone(), |dir, o| resolve(&dir, &o.value, env));
                found.push(GitCall {
                    sub: call.sub.clone(),
                    args: call.args.clone(),
                    options: call.options.clone(),
                    explicit_dir: moved || named,
                    dir: acts_in,
                    unparsed: false,
                });
            }
        } else if lead_index(&words, |name, _| is_move(name), &WalkOptions::default()).is_some() {
            moved = true;
        }
        if depth < MAX_NESTING {
            for run in command_runs(&segment.text, shell) {
                for dir in &dirs {
                    collect(&run.text, run.shell, dir, depth + 1, env, found);
                }
            }
        }
    }
}

pub fn git_calls(command: &str, shell: &str, cwd: &str, env: &Env) -> Vec<GitCall> {
    let mut found = Vec::new();
    collect(command, shell, cwd, 0, env, &mut found);
    found
}

/// The first call whose subcommand is one of `subs`.
pub fn first_git_call(command: &str, subs: &[&str], shell: &str, cwd: &str, env: &Env) -> Option<GitCall> {
    git_calls(command, shell, cwd, env).into_iter().find(|call| subs.contains(&call.sub.as_str()))
}

/// The first `git commit`; an untrusted line the legacy pattern reads as a commit yields an `unparsed` call.
pub fn commit_call(command: &str, shell: &str, cwd: &str, env: &Env) -> Option<GitCall> {
    let found = first_git_call(command, &[COMMIT], shell, cwd, env);
    if found.is_some() || !segments(command, shell).ambiguous() || !LEGACY_COMMIT.is_match(command) {
        return found;
    }
    Some(GitCall {
        sub: COMMIT.to_string(),
        args: Vec::new(),
        options: Vec::new(),
        dir: cwd.to_string(),
        explicit_dir: false,
        unparsed: true,
    })
}
