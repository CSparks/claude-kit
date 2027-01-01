//! The CMake test programs a shell command starts from where the build put them (hooks/lib/in-place-test-runs.mjs).
//!
//! A run is a segment whose command word (after env assignments and loop or `time`-style words) names a test program.
//! The quoted command of `builds --run`, `bash -c` and `eval` is read as a command of its own. A call that only lists
//! tests or prints help or the version starts no run.

use std::sync::LazyLock;

use kit_base::jspath::{resolve, Style};
use kit_base::Env;
use regex::Regex;

use crate::deeper_commands::Deeper;
use crate::runner_texts::runner_texts;
use crate::shell_cwd::command_cwd_each;
use crate::shell_segments::{dequoted, segments, shell_tokens, to_path};

use super::cmake_test_exe::cmake_test_exe;
use super::pattern;

const WRAP_DEPTH: usize = 4;

static ENV_ASSIGN: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_][A-Za-z0-9_]*="));
static PREFIX_WORD: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i-u)^(?:do|then|else|elif|while|until|if|!|\{|\(|time|sudo|command|exec|nohup|env)$"));
static LISTS_ONLY: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(?:--list-[A-Za-z0-9_-]+|--gtest_list_tests|--help|--version|-h|-\?)$"));
static PATH_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i-u)[\\/]|\.exe$"));

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    /// The command word as typed, without its quotes.
    pub word: String,
    pub exe: String,
    /// The words after it, as typed.
    pub args: Vec<String>,
}

fn collect(command: &str, cwd: &str, shell: &str, depth: usize, env: &Env, found: &mut Vec<Run>) {
    let parts = segments(command, shell).parts;
    for (part, here) in parts.iter().zip(command_cwd_each(command, &parts, cwd, shell, env)) {
        let words = shell_tokens(&part.text);
        let Some(lead) = words.iter().position(|w| !ENV_ASSIGN.is_match(w) && !PREFIX_WORD.is_match(w)) else { continue };
        let word = dequoted(&words[lead]);
        let slashed = word.replace('\\', "/");
        let name = slashed.rsplit('/').next().unwrap_or("");
        let name = match name.len().checked_sub(4).and_then(|at| name.get(at..).map(|end| (at, end))) {
            Some((at, end)) if end.eq_ignore_ascii_case(".exe") => &name[..at],
            _ => name,
        };
        let rest = &words[lead + 1..];
        for inner in runner_texts(name, rest, shell, false) {
            if depth < WRAP_DEPTH {
                collect(&inner.text, &here, inner.shell, depth + 1, env, found);
                continue;
            }
            // Deeper than is read, each word that names a test program counts as its run.
            for word in Deeper::from(inner.text.as_str()).words().into_iter().filter(|word| PATH_WORD.is_match(word)) {
                let path = resolve(Style::native(), &here, &[&to_path(&word, env)]);
                found.extend(cmake_test_exe(&here, &path).map(|test| Run { word, exe: test.exe, args: Vec::new() }));
            }
        }
        if !PATH_WORD.is_match(&word) {
            continue;
        }
        let Some(test) = cmake_test_exe(&here, &resolve(Style::native(), &here, &[&to_path(&word, env)])) else { continue };
        if !rest.iter().any(|a| LISTS_ONLY.is_match(&dequoted(a))) {
            found.push(Run { word, exe: test.exe, args: rest.to_vec() });
        }
    }
}

pub fn in_place_test_runs(command: &str, cwd: &str, shell: &str, env: &Env) -> Vec<Run> {
    let mut found = Vec::new();
    collect(command, cwd, shell, 0, env, &mut found);
    found
}
