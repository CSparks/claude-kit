//! `git merge-file` rewrites its first file in place. A call that sends the result to stdout or the object store has no
//! target; one with no file operand the scan can name is an unread hit.

use std::sync::LazyLock;

use regex::Regex;

use super::scan_types::{Ambiguous, Hit, ScanOptions};
use super::shell_write_scan::patterns::pattern;
use crate::js;
use crate::targets::code_fed_hits::unread_hit;

const GIT_OPTIONS_WITH_VALUE: &[&str] =
    &["-C", "-c", "--git-dir", "--work-tree", "--namespace", "--super-prefix", "--config-env", "--attr-source"];
const SPAN_LENGTH: usize = 80;

static WORD: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r#""([^"]*)"|'([^']*)'|([^{}]+)"#, js::SPACE_CLASS)));
static ENV_ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z0-9_]+="));
static REDIRECT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9]*[<>]"));

fn words_of(text: &str) -> Vec<&str> {
    WORD.captures_iter(text)
        .filter_map(|m| m.get(1).or_else(|| m.get(2)).or_else(|| m.get(3)))
        .map(|m| m.as_str())
        .take_while(|w| !REDIRECT.is_match(w))
        .collect()
}

/// The first file among the operands, and whether the result leaves the files alone.
fn operands_of<'a>(operands: &[&'a str]) -> (Option<&'a str>, bool) {
    let mut files = Vec::new();
    let mut elsewhere = false;
    let mut rest = operands.iter().copied();
    while let Some(word) = rest.next() {
        match word {
            "--" => {
                files.extend(rest.by_ref());
                break;
            }
            "--stdout" | "--object-id" => elsewhere = true,
            "--diff-algorithm" | "--marker-size" => {
                rest.next();
            }
            _ if word.starts_with("--") => {}
            _ => {
                let cluster = word.strip_prefix('-').filter(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_alphabetic()));
                let Some(letters) = cluster else {
                    files.push(word);
                    continue;
                };
                for (at, letter) in letters.char_indices() {
                    elsewhere |= letter == 'p';
                    if letter != 'L' {
                        continue;
                    }
                    if at == letters.len() - 1 {
                        rest.next();
                    }
                    break;
                }
            }
        }
    }
    (files.first().copied(), elsewhere)
}

/// The file a `git merge-file` call in a git-led segment rewrites.
pub fn merge_file_hits(text: &str, options: &ScanOptions) -> Vec<Hit> {
    let words = words_of(text);
    let word = |i: usize| words.get(i).copied().unwrap_or("");
    let mut at = 0;
    while ENV_ASSIGNMENT.is_match(word(at)) {
        at += 1;
    }
    if !word(at).eq_ignore_ascii_case("git") {
        return Vec::new();
    }
    at += 1;
    while at < words.len() && words[at].starts_with('-') {
        at += if GIT_OPTIONS_WITH_VALUE.contains(&words[at]) { 2 } else { 1 };
    }
    if word(at) != "merge-file" {
        return Vec::new();
    }
    let (target, elsewhere) = operands_of(&words[at + 1..]);
    if elsewhere {
        return Vec::new();
    }
    match target.filter(|t| !t.is_empty() && !t.contains(['$', '`'])) {
        Some(target) => options.policy.hit(target).into_iter().collect(),
        None => {
            let units = js::units(text);
            vec![unread_hit(
                options.policy,
                &Ambiguous {
                    reason: "git merge-file with no file operand the scan can name".to_string(),
                    at: 0,
                    span: js::string(js::slice(&units, 0, SPAN_LENGTH)),
                    trigger: "git merge-file".to_string(),
                },
            )]
        }
    }
}
