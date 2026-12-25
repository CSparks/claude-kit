//! The file every `>` or `>>` of a command names. The target is read as the shell reads a word, so adjacent pieces join
//! and a quoted span holding a space stays whole. Text the lexer cannot read as one word is judged both ways: the first
//! span or run, and the raw run. Under bash a word is judged as written and with its escapes resolved.

use std::sync::LazyLock;

use regex::Regex;

use super::pattern;
use super::quoting::quoted_positions;
use crate::inert::shell_capable_code::is_shell_capable;
use crate::js::{self, SPACE_CLASS};
use crate::shell_lexer::{lex, LexOptions, TokenKind};

const TARGET_WINDOW: usize = 512;

// A quoted span read whole, else a run up to whitespace (a backslash before whitespace escapes it).
static SPAN_OR_RUN: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    pattern(&format!(r#"^(?:"([^"]*)"|'([^']*)'|["']?((?:\\[{s}]|[^{s}"'|;&<>)`])+))"#))
});
static OPERATOR: LazyLock<Regex> = LazyLock::new(|| pattern(r">>?"));
// `>&2`, `>&-`, `>&3-`: a descriptor is duplicated, closed or moved, and no file is named.
static DESCRIPTOR: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:[0-9]+-?|-)$"));
static NO_TARGET: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[|;&<>)`]"));
static RAW_RUN: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"^[^{SPACE_CLASS}|;&<>)`]+")));
static SUBSTITUTION: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\(|`"));
static INLINE_PROGRAM: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    pattern(&format!(r"^[{s}]*(?:node[{s}]+(?:-e|-p|--eval|--print)|python[0-9.]*[{s}]+-c)[{s}]+'([^']*)'"))
});

/// The quote each unit stands in, zero outside: a unit is quoted only when it is so with `$'...'` read both as bash
/// does and as a plain string.
fn enclosing_quotes(text: &[u16], shell: &str) -> Vec<u16> {
    let bash = shell == "bash";
    let mut quoted = quoted_positions(text, bash, false);
    if shell != "powershell" {
        for (plain, escaped) in quoted.iter_mut().zip(quoted_positions(text, true, true)) {
            if escaped == 0 {
                *plain = 0;
            }
        }
    }
    quoted
}

/// True when the word behind `>&` is a descriptor. `quote` is the quote the operator stands in, which ends the word.
/// A line the lexer cannot settle names a file.
fn names_descriptor(behind: &str, quote: u16, shell: &str) -> bool {
    let behind = behind.trim_start_matches([' ', '\t']);
    let end = char::from_u32(quote.into()).filter(|c| *c != '\0').and_then(|c| behind.find(c));
    let behind = &behind[..end.unwrap_or(behind.len())];
    let lexed = lex(behind, LexOptions::shell(shell));
    let word = lexed.tokens.iter().find(|t| t.kind == TokenKind::Word);
    lexed.ambiguity.is_none() && word.is_some_and(|w| w.start == 0 && DESCRIPTOR.is_match(&w.value))
}

fn first_span(rest: &str) -> Option<String> {
    let found = SPAN_OR_RUN.captures(rest)?;
    found.get(1).or_else(|| found.get(2)).or_else(|| found.get(3)).map(|m| m.as_str().to_string())
}

fn targets_at(rest: &str, shell: &str) -> Vec<String> {
    let units = js::units(rest);
    let window_units = js::slice(&units, 0, TARGET_WINDOW);
    let window = js::string(window_units);
    let lexed = lex(&window, LexOptions::shell(shell));
    let word = lexed.tokens.iter().find(|t| t.kind == TokenKind::Word);
    if let Some(word) = word {
        let cut = units.len() > window_units.len() && word.end >= window_units.len();
        if word.start == 0 && !cut && !lexed.marks.iter().any(|m| m.at < word.end) {
            let mut spellings = vec![word.literal.clone()];
            if shell == "bash" {
                spellings.push(word.value.clone());
            }
            if SUBSTITUTION.is_match(&word.raw) {
                spellings.extend(first_span(rest));
                spellings.push(word.raw.clone());
            }
            return spellings;
        }
    }
    let raw = RAW_RUN.find(rest).map(|m| m.as_str().replace(['"', '\'', '`'], ""));
    first_span(rest).into_iter().chain(raw).collect()
}

/// The unit range of the single-quoted program that leads `text` as `node -e '<code>'` or `python -c '<code>'` and
/// cannot reach a shell: bash redirects nothing from inside it.
fn inline_program_span(text: &str, shell: &str) -> (usize, usize) {
    let found = if shell == "bash" { INLINE_PROGRAM.captures(text) } else { None };
    let spans = found.as_ref().and_then(|c| Some((c.get(0)?, c.get(1)?)));
    match spans {
        Some((all, code)) if !is_shell_capable(code.as_str()) => {
            let end = js::unit_index(text, all.end());
            (end - js::units(code.as_str()).len() - 1, end)
        }
        _ => (0, 0),
    }
}

/// The text behind an operator that names the file: past the `|` of `>|` and the `&` of `>&file`. `None` when the
/// operator names no file.
fn target_text<'a>(behind: &'a str, quote: u16, shell: &str) -> Option<&'a str> {
    let rest = if let Some(rest) = behind.strip_prefix('|') {
        rest
    } else if let Some(rest) = behind.strip_prefix('&') {
        if names_descriptor(rest, quote, shell) {
            return None;
        }
        rest
    } else {
        behind
    };
    Some(rest.trim_start_matches(js::is_space))
}

/// One target per redirect, a fallback adding more. With `outside_quotes` a `>` inside a quoted span is skipped. A `>`
/// after `-` or `=` is an arrow only inside quotes or an inline program; bare, the shell redirects there.
pub fn redirect_targets(text: &str, outside_quotes: bool, shell: &str) -> Vec<String> {
    let quoted = enclosing_quotes(&js::units(text), shell);
    let (from, to) = inline_program_span(text, shell);
    let mut out = Vec::new();
    for found in OPERATOR.find_iter(text) {
        let at = js::unit_index(text, found.start());
        let quote = quoted.get(at).copied().unwrap_or_default();
        let inside = quote != 0;
        let arrow = text[..found.start()].ends_with(['-', '=']) && found.len() == 1;
        if (inside && (outside_quotes || arrow)) || (at >= from && at < to) {
            continue;
        }
        let Some(rest) = target_text(&text[found.end()..], quote, shell) else { continue };
        if rest.is_empty() || NO_TARGET.is_match(rest) {
            continue;
        }
        let mut seen = Vec::new();
        for target in targets_at(rest, shell) {
            if !target.is_empty() && !seen.contains(&target) {
                seen.push(target);
            }
        }
        out.extend(seen);
    }
    out
}
