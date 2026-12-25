//! `install` is the coreutils copy unless a known non-copying command positively owns it (`install_owner`): a package
//! manager's subcommand or a build tool's target. Any other command word before it leaves it a copy.

use std::sync::LazyLock;

use regex::Regex;

use super::install_owner::{install_word_count, owner_lead_index, unowned_installs};
use crate::command_lead::command_name;
use crate::js;
use crate::lead_command_walk::{cleaned, command_tokens, substitutions, MAX_NESTING};
use crate::runner_texts::{runner_texts, RunText};
use crate::shell_lexer::{words, LexOptions};
use crate::shell_segments::{blind_segments, segments};

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static INSTALL_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u:\b)[Ii][Nn][Ss][Tt][Aa][Ll][Ll](?-u:\b)"));
static BLIND_COMMAND_START: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\(|[<>]\(|[`(){}]"));
static AFTER_REDIRECT: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"[<>][&|]?[{}]*$", js::SPACE_CLASS)));

/// One segment's command words as the shell reads them, redirections and their targets left out.
fn command_words(text: &str, shell: &str) -> Vec<String> {
    let read: Vec<String> =
        words(text, LexOptions::shell(shell)).into_iter().filter(|w| !w.redirect).map(|w| w.value).collect();
    cleaned(&read)
}

fn count_unowned(text: &str, shell: &str, depth: usize) -> usize {
    let mut unowned = 0;
    for seg in &segments(text, shell).parts {
        unowned += unowned_installs(&command_words(&seg.text, shell));
        if depth >= MAX_NESTING {
            continue;
        }
        let tokens = cleaned(&command_tokens(&seg.text));
        let mut runs: Vec<RunText> = tokens
            .iter()
            .enumerate()
            .flat_map(|(i, token)| runner_texts(&command_name(token), &tokens[i + 1..], shell, false))
            .collect();
        runs.extend(substitutions(&seg.text, shell).into_iter().map(|text| RunText { text, shell }));
        for run in runs {
            unowned += count_unowned(&run.text, run.shell, depth + 1);
        }
    }
    unowned
}

/// The blind words without the one a redirection names.
fn blind_words(text: &str) -> Vec<String> {
    let source = js::units(text);
    let read: Vec<String> = words(text, LexOptions { blind: true, ..LexOptions::default() })
        .into_iter()
        .filter(|w| !AFTER_REDIRECT.is_match(&js::string(js::slice(&source, 0, w.start))))
        .map(|w| w.raw)
        .collect();
    cleaned(&read)
}

fn blind_runs(words: &[String], i: usize) -> Vec<RunText<'static>> {
    runner_texts(&command_name(&words[i]), &words[i + 1..], "", true)
}

/// The first runner the owner walk can reach, never a word it skipped as a wrapper option's value or an operand.
fn blind_runner(words: &[String]) -> Option<usize> {
    let lead = owner_lead_index(words)?;
    (lead..words.len()).find(|&i| !blind_runs(words, i).is_empty())
}

fn count_blind_unowned(piece: &str, depth: usize) -> usize {
    let mut unowned = 0;
    for part in BLIND_COMMAND_START.split(piece) {
        let words = blind_words(part);
        let Some(runner) = (depth < MAX_NESTING).then(|| blind_runner(&words)).flatten() else {
            unowned += unowned_installs(&words);
            continue;
        };
        let nested = blind_runs(&words, runner);
        let covered: usize = nested.iter().map(|run| install_word_count(&blind_words(&run.text))).sum();
        unowned += unowned_installs(&words[..=runner]);
        unowned += install_word_count(&words[runner + 1..]).saturating_sub(covered);
        for run in &nested {
            for seg in blind_segments(&run.text) {
                unowned += count_blind_unowned(&seg.text, depth + 1);
            }
        }
    }
    unowned
}

/// True when every `install` word of the segment is owned: in the segment itself, in the string a shell, ssh, find -exec or
/// trap runs, in a substitution.
pub fn leads_no_install(text: &str, shell: &str) -> bool {
    count_unowned(text, shell, 0) == 0
}

/// One blind segment with every `install` word blanked when an owner holds each of them.
pub fn blank_argument_install(piece: &str) -> String {
    if count_blind_unowned(piece, 0) == 0 {
        INSTALL_WORD.replace_all(piece, " ").into_owned()
    } else {
        piece.to_string()
    }
}

/// The same for an exactly read segment: cut on every operator once [`leads_no_install`] holds for the whole of it.
pub fn blank_segment_installs(text: &str, shell: &str) -> String {
    if !leads_no_install(text, shell) {
        return blank_argument_install(text);
    }
    blind_segments(text).iter().map(|part| blank_argument_install(&part.text)).collect::<Vec<_>>().join(" ; ")
}
