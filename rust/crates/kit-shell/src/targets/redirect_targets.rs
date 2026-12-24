//! The file every `>` or `>>` of a command names. The target is read as the shell reads a word, so adjacent pieces join
//! and a quoted span holding a space stays whole. Text the lexer cannot read as one word is judged both ways: the first
//! span or run, and the raw run. Under bash a word is judged as written and with its escapes resolved.

use std::sync::LazyLock;

use regex::Regex;

use super::pattern;
use crate::inert::shell_capable_code::is_shell_capable;
use crate::js::{self, u, SPACE_CLASS};
use crate::shell_lexer::{lex, LexOptions, TokenKind};

const TARGET_WINDOW: usize = 512;

// A quoted span read whole, else a run up to whitespace (a backslash before whitespace escapes it).
static SPAN_OR_RUN: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    pattern(&format!(r#"^(?:"([^"]*)"|'([^']*)'|["']?((?:\\[{s}]|[^{s}"'|;&<>)`])+))"#))
});
static OPERATOR: LazyLock<Regex> = LazyLock::new(|| pattern(r">>?"));
// `>&2`, `2>&1`, `>&-`, `>&3-`: a descriptor is duplicated, moved or closed, and no file is named.
static DESCRIPTOR: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    pattern(&format!(r#"^&[ \t]*(?:[0-9]+-?|-)(?:$|[{s}|;&<>)`"'])"#))
});
static NO_TARGET: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[|;&<>)`]"));
static RAW_RUN: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"^[^{SPACE_CLASS}|;&<>)`]+")));
static SUBSTITUTION: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\(|`"));
static INLINE_PROGRAM: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    pattern(&format!(r"^[{s}]*(?:node[{s}]+(?:-e|-p|--eval|--print)|python[0-9.]*[{s}]+-c)[{s}]+'([^']*)'"))
});

/// Which units of `text` stand inside quotes.
fn quoted_positions(text: &[u16], bash_escapes: bool) -> Vec<bool> {
    let mut quoted = vec![false; text.len() + 1];
    let mut open = 0;
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        let quote = c == u(b'"') || c == u(b'\'');
        quoted[i] = open != 0 || quote;
        if bash_escapes && c == u(b'\\') && open != u(b'\'') {
            quoted[i + 1] = true;
            i += 2;
            continue;
        }
        if open != 0 {
            if c == open {
                open = 0;
            }
        } else if quote {
            open = c;
        }
        i += 1;
    }
    quoted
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
fn target_text(behind: &str) -> Option<&str> {
    let rest = if let Some(rest) = behind.strip_prefix('|') {
        rest
    } else if DESCRIPTOR.is_match(behind) {
        return None;
    } else {
        behind.strip_prefix('&').unwrap_or(behind)
    };
    Some(rest.trim_start_matches(js::is_space))
}

/// One target per redirect, a fallback adding more. With `outside_quotes` a `>` inside a quoted span is skipped. A `>`
/// after `-` or `=` is an arrow only inside quotes or an inline program; bare, the shell redirects there.
pub fn redirect_targets(text: &str, outside_quotes: bool, shell: &str) -> Vec<String> {
    let quoted = quoted_positions(&js::units(text), shell == "bash");
    let (from, to) = inline_program_span(text, shell);
    let mut out = Vec::new();
    for found in OPERATOR.find_iter(text) {
        let at = js::unit_index(text, found.start());
        let inside = quoted.get(at) == Some(&true);
        let arrow = text[..found.start()].ends_with(['-', '=']) && found.len() == 1;
        if (inside && (outside_quotes || arrow)) || (at >= from && at < to) {
            continue;
        }
        let Some(rest) = target_text(&text[found.end()..]) else { continue };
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
