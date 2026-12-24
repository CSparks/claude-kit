//! The quoted remote command of an ssh call runs on another machine: its file operands are no local writes.
//!
//! Each quoted remote-command word that follows the host is replaced by spaces, length kept. ssh is found where it leads the
//! segment past wrappers and inside the quoted string of a shell, `eval` or `builds --run` that leads it. Fails closed, text
//! left whole, unless the quotes balance, every ssh option is known safe and the host is a plain remote name or address.

use std::sync::LazyLock;

use regex::Regex;

use super::ssh_local_host::is_plain_remote_host;
use crate::command_lead::{command_name, lead_index, WalkOptions};
use crate::js;
use crate::lead_command_walk::MAX_NESTING;
use crate::runner_texts::{runner_texts, ssh_call};

const SAFE_OPTION_LETTERS: &str = "ipltvqT46n";
/// JavaScript's `.`.
const DOT: &str = r"[^\n\r\u{2028}\u{2029}]";

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static WORD: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r#"(?:"(?:[^"\\]|\\{DOT})*"|'[^']*'|\\[\s\S]|[^{}"'\\])+"#, js::SPACE_CLASS))
});
static SINGLE_QUOTED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^'([^']*)'$"));
static DOUBLE_QUOTED: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r#"^"((?:[^"\\]|\\{DOT})*)"$"#)));
static ESCAPED_PAIR: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"\\{DOT}")));
static DOUBLE_QUOTE_ESCAPE: LazyLock<Regex> = LazyLock::new(|| pattern(r#"\\["\\$`]"#));

struct Quoted<'a> {
    token: &'a str,
    /// The UTF-16 index of the token.
    at: usize,
}

/// The words with their positions; `None` when something besides white space stands between them.
fn words_with_positions(text: &str) -> Option<Vec<Quoted<'_>>> {
    let mut words = Vec::new();
    let mut end = 0;
    let mut units = 0;
    for found in WORD.find_iter(text) {
        let gap = &text[end..found.start()];
        if !js::trim(gap).is_empty() {
            return None;
        }
        units += gap.encode_utf16().count();
        words.push(Quoted { token: found.as_str(), at: units });
        units += found.as_str().encode_utf16().count();
        end = found.end();
    }
    js::trim(&text[end..]).is_empty().then_some(words)
}

fn quoted_body<'a>(token: &'a str, pattern: &Regex) -> Option<&'a str> {
    pattern.captures(token).and_then(|c| c.get(1)).map(|m| m.as_str())
}

/// The remote command word's body when only the remote shell can expand it.
fn remote_body(token: &str) -> Option<&str> {
    quoted_body(token, &SINGLE_QUOTED).or_else(|| {
        let body = quoted_body(token, &DOUBLE_QUOTED)?;
        let unescaped = ESCAPED_PAIR.replace_all(body, "");
        (!unescaped.contains(['$', '`'])).then_some(body)
    })
}

/// The text a quoted word hands a nested shell, when it reads the same raw as after the outer shell's unescaping.
fn nested_body(token: &str) -> Option<&str> {
    quoted_body(token, &SINGLE_QUOTED)
        .or_else(|| quoted_body(token, &DOUBLE_QUOTED).filter(|body| !DOUBLE_QUOTE_ESCAPE.is_match(body)))
}

/// The index of an `ssh` word in command position: no flag stands directly before it.
fn ssh_lead_index(tokens: &[&str]) -> Option<usize> {
    let matches = |name: &str, rest: &[&str]| {
        let before = (tokens.len() - rest.len()).checked_sub(2).map(|i| tokens[i]);
        name.eq_ignore_ascii_case("ssh") && !before.is_some_and(|word| word.starts_with('-'))
    };
    lead_index(tokens, matches, &WalkOptions::default())
}

/// The host index of an ssh call whose every option is known safe and whose host provably names another machine.
fn remote_host_index(operands: &[&str]) -> Option<usize> {
    let call = ssh_call(operands);
    call.host.filter(|&host| {
        call.letters.iter().all(|&letter| SAFE_OPTION_LETTERS.contains(letter)) && is_plain_remote_host(operands[host])
    })
}

/// A remote word whose body leads with `-` is an option ssh reads after the host, so it is never masked.
fn mask_remote(text: &str, words: &[Quoted], tokens: &[&str], ssh_at: usize) -> String {
    let Some(host) = remote_host_index(&tokens[ssh_at + 1..]) else { return text.to_string() };
    let mut out = js::units(text);
    for word in words.iter().skip(ssh_at + host + 2) {
        match remote_body(word.token) {
            Some(body) if !body.starts_with('-') => {
                let length = word.token.encode_utf16().count();
                out[word.at..word.at + length].fill(js::u(b' '));
            }
            _ => break,
        }
    }
    js::string(&out)
}

fn mask_nested(text: &str, words: &[Quoted], tokens: &[&str], lead_at: usize, depth: usize) -> String {
    let mut out = js::units(text);
    for run in runner_texts(&command_name(tokens[lead_at]), &tokens[lead_at + 1..], "", false) {
        let holds = |w: &&Quoted| nested_body(w.token) == Some(run.text.as_str());
        let Some(word) = words.iter().skip(lead_at + 1).find(holds) else { continue };
        let inner = mask_at(&run.text, depth + 1);
        if inner != run.text {
            // Masking keeps the length in units.
            let inner = js::units(&inner);
            out[word.at + 1..word.at + 1 + inner.len()].copy_from_slice(&inner);
        }
    }
    js::string(&out)
}

fn mask_at(text: &str, depth: usize) -> String {
    let Some(words) = words_with_positions(text) else { return text.to_string() };
    let tokens: Vec<&str> = words.iter().map(|w| w.token).collect();
    if let Some(ssh_at) = ssh_lead_index(&tokens) {
        return mask_remote(text, &words, &tokens, ssh_at);
    }
    if depth >= MAX_NESTING {
        return text.to_string();
    }
    let runs = |name: &str, rest: &[&str]| !name.eq_ignore_ascii_case("ssh") && !runner_texts(name, rest, "", false).is_empty();
    match lead_index(&tokens, runs, &WalkOptions::default()) {
        Some(lead_at) => mask_nested(text, &words, &tokens, lead_at, depth),
        None => text.to_string(),
    }
}

/// One segment's text with each such remote command blanked.
pub fn mask_ssh_remote(text: &str) -> String {
    mask_at(text, 0)
}
