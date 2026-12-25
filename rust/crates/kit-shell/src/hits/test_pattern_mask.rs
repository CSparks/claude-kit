//! Blanks the quoted regular expression `node` takes as `--test-name-pattern` or `--test-skip-pattern`: node matches test
//! names with it and runs none of its words. Only node's own options count, and a value the shell runs something for stays.

use crate::js;
use crate::shell_lexer::{words, LexOptions, Token};

const FLAGS: [&str; 2] = ["--test-name-pattern", "--test-skip-pattern"];
const FILLER: u8 = b'x';

fn is_assignment(word: &str) -> bool {
    let name = word.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
    name > 0 && !word.as_bytes()[0].is_ascii_digit() && word.as_bytes().get(name) == Some(&b'=')
}

/// `^\d+(?:\.\d+)?[smhd]?$`.
fn is_duration(word: &str) -> bool {
    let word = word.strip_suffix(['s', 'm', 'h', 'd']).unwrap_or(word);
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    match word.split_once('.') {
        Some((whole, part)) => digits(whole) && digits(part),
        None => digits(word),
    }
}

/// The span inside the quotes of `value`, which starts at unit `at`, when it is one inert quoted string.
fn inside(value: &str, at: usize) -> Option<(usize, usize)> {
    let quoted = ['"', '\''].iter().any(|&q| {
        value.len() >= 2 && value.starts_with(q) && value.ends_with(q) && !value[1..value.len() - 1].contains(q)
    });
    let runs = value.starts_with('"') && (value.contains("$(") || value.contains('`'));
    (quoted && !runs).then(|| (at + 1, at + value.encode_utf16().count() - 1))
}

fn pattern_spans(tokens: &[Token]) -> Vec<(usize, usize)> {
    let raw = |i: usize| tokens.get(i).map_or("", |t| t.raw.as_str());
    let Some(mut i) = tokens.iter().position(|t| !is_assignment(&t.raw)) else { return Vec::new() };
    if raw(i) == "timeout" && is_duration(raw(i + 1)) {
        i += 2;
    }
    if raw(i) != "node" && raw(i) != "node.exe" {
        return Vec::new();
    }
    let mut spans = Vec::new();
    i += 1;
    while raw(i).starts_with('-') {
        if let Some(flag) = FLAGS.iter().find(|flag| raw(i).starts_with(**flag)) {
            let separate = !raw(i)[flag.len()..].starts_with('=');
            if separate {
                i += 1;
            }
            let skip = if separate { 0 } else { flag.len() + 1 };
            if let Some(token) = tokens.get(i) {
                spans.extend(inside(&token.raw[skip..], token.start + skip));
            }
        }
        i += 1;
    }
    spans
}

/// The same text, each such value's characters replaced, same length.
pub fn mask_test_pattern(text: &str, shell: &str) -> String {
    let spans = pattern_spans(&words(text, LexOptions::shell(shell)));
    if spans.is_empty() {
        return text.to_string();
    }
    let mut units = js::units(text);
    for (from, to) in spans {
        let end = to.min(units.len());
        units[from.min(end)..end].fill(js::u(FILLER));
    }
    js::string(&units)
}
