//! The git calls a shell command line makes, found by parsing the line, never by matching its text: every call in order,
//! past wrappers and env assignments, global options, and inside the commands a call runs.

use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use regex::Regex;

use crate::command_lead::{lead_index, WalkOptions};
use crate::git_subcommand::{git_command, GitOption};
use crate::js;
use crate::lead_command_walk::{cleaned, command_runs, command_tokens, MAX_NESTING};
use crate::shell_cwd::is_directory;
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
    /// The directory the call acts in: the `cd` segments before it, then each `-C` in turn.
    pub dir: String,
    /// A `cd` segment or a `-C` option names the directory.
    pub explicit_dir: bool,
    /// A line whose quoting cannot be trusted that reads as a commit.
    pub unparsed: bool,
}

fn is_git(name: &str, _: &[String]) -> bool {
    name.eq_ignore_ascii_case("git")
}

fn is_cd(name: &str, _: &[String]) -> bool {
    ["cd", "chdir", "pushd", "set-location", "sl"].iter().any(|cd| name.eq_ignore_ascii_case(cd))
}

fn words_of(text: &str) -> Vec<String> {
    cleaned(&command_tokens(text)).iter().map(|w| dequoted(w)).collect()
}

fn resolve(dir: &str, path: &str, env: &Env) -> String {
    jspath::resolve(Style::native(), dir, &[&to_path(path, env)])
}

fn dir_after_cd(dir: String, words: &[String], env: &Env) -> String {
    let operand = lead_index(words, is_cd, &WalkOptions::default()).and_then(|at| {
        words[at + 1..].iter().find(|w| !w.starts_with('-') && w.to_lowercase() != "/d")
    });
    let Some(operand) = operand.filter(|w| !w.is_empty()) else { return dir };
    let next = resolve(&dir, operand, env);
    if is_directory(&next) { next } else { dir }
}

fn collect(text: &str, shell: &str, cwd: &str, depth: usize, env: &Env, found: &mut Vec<GitCall>) {
    let mut dir = cwd.to_string();
    let mut moved = false;
    let read = segments(text, shell);
    let parts = if read.ambiguous() { blind_segments(text) } else { read.parts };
    for segment in &parts {
        let words = words_of(&segment.text);
        if let Some(at) = lead_index(&words, is_git, &WalkOptions::default()) {
            let call = git_command(&words[at + 1..]);
            let named = call.options.iter().any(|o| o.flag == DIR_FLAG);
            let acts_in = call
                .options
                .iter()
                .filter(|o| o.flag == DIR_FLAG)
                .fold(dir.clone(), |dir, o| resolve(&dir, &o.value, env));
            found.push(GitCall {
                sub: call.sub,
                args: call.args,
                options: call.options,
                dir: acts_in,
                explicit_dir: moved || named,
                unparsed: false,
            });
        } else if lead_index(&words, is_cd, &WalkOptions::default()).is_some() {
            dir = dir_after_cd(dir, &words, env);
            moved = true;
        }
        if depth < MAX_NESTING {
            for run in command_runs(&segment.text, shell) {
                collect(&run.text, run.shell, &dir, depth + 1, env, found);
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
