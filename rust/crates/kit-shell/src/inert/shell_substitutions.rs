//! The command and process substitutions a shell line runs. Every index is a UTF-16 unit index.
//!
//! Closed by construction: the reader models only plain words, single and double quotes, escapes, nested `$(` and
//! backticks, a simple `${name}`, and bare parentheses that balance. Anything else makes a substitution's end
//! unreadable, so a construct the reader does not model can never be read as ended early. Nesting past [`MAX_DEPTH`] is
//! unreadable too.

use std::sync::LazyLock;

use regex::Regex;

use crate::js::{self, u};
use crate::shell_lexer_rules::{is_plain_hash_lead, is_typographic_quote, reads_typographic_quote};

const PARAM_WINDOW: usize = 40;
const WORD_WINDOW: usize = 6;
/// Keeps a hostile line from exhausting the stack of the resident process.
pub const MAX_DEPTH: usize = 200;

static SIMPLE_PARAM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\$\{(?:[#!]?[A-Za-z_][A-Za-z0-9_]*|[0-9@*#?$!-])\}")
        .unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Substitution {
    pub start: usize,
    pub end: usize,
    pub body: String,
    /// It sits inside double quotes.
    pub quoted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Substitutions {
    /// Every outermost substitution the shell runs, in text order.
    pub found: Vec<Substitution>,
    /// The line holds something this reader does not model; a caller that must not miss a substitution refuses it.
    pub unreadable: bool,
    /// The first unmodeled construct; `None` for none, or for an open quote or stray parenthesis.
    pub unreadable_at: Option<usize>,
}

fn escape_of(powershell: bool) -> u16 {
    if powershell { u(b'`') } else { u(b'\\') }
}

fn simple_param(text: &[u16], at: usize) -> Option<usize> {
    let window = js::string(js::slice(text, at, at + PARAM_WINDOW));
    SIMPLE_PARAM.find(&window).map(|m| m.end())
}

fn at_word_start(text: &[u16], i: usize) -> bool {
    i == 0 || text.get(i - 1).is_some_and(|&c| js::is_space_unit(c) || js::in_set(c, ";&|("))
}

/// The index just past the backtick that closes the pair opened at `at`.
fn backtick_end(text: &[u16], at: usize) -> Option<usize> {
    let mut i = at + 1;
    while i < text.len() {
        if text[i] == u(b'\\') {
            i += 1;
        } else if text[i] == u(b'`') {
            return Some(i + 1);
        }
        i += 1;
    }
    None
}

/// Past a `$` construct at `at` this reader models; `at` itself for a plain `$`; `None` for one it does not.
fn dollar_end(text: &[u16], at: usize, powershell: bool, in_double: bool, depth: usize) -> Option<usize> {
    let next = text.get(at + 1).copied();
    if next == Some(u(b'(')) {
        if js::is(text, at + 2, b'(') {
            return None;
        }
        return paren_end(text, at + 2, powershell, depth + 1);
    }
    if next == Some(u(b'{')) {
        return simple_param(text, at).map(|len| at + len);
    }
    if next == Some(u(b'[')) || (!in_double && next == Some(u(b'\''))) {
        return None;
    }
    Some(at)
}

/// Past a substitution or `$` construct that starts at `at`; `at` itself when none does.
fn nested_end(text: &[u16], at: usize, powershell: bool, in_double: bool, depth: usize) -> Option<usize> {
    if js::is(text, at, b'`') && !powershell {
        return backtick_end(text, at);
    }
    if js::is(text, at, b'$') { dollar_end(text, at, powershell, in_double, depth) } else { Some(at) }
}

/// Past the double quote that closes a string whose body starts at `from`.
fn double_quote_end(text: &[u16], from: usize, powershell: bool, depth: usize) -> Option<usize> {
    let mut i = from;
    while i < text.len() {
        let ch = text[i];
        if ch == escape_of(powershell) {
            i += 2;
            continue;
        }
        if ch == u(b'"') {
            return Some(i + 1);
        }
        let end = nested_end(text, i, powershell, true, depth)?;
        i = if end > i { end } else { i + 1 };
    }
    None
}

/// The text at `at`, outside any quote, starts a construct this reader does not model.
fn unmodeled_at(text: &[u16], at: usize, powershell: bool) -> bool {
    let ch = text[at];
    let next = text.get(at + 1).copied();
    if ch == u(b'#') {
        return at == 0 || !is_plain_hash_lead(text[at - 1]);
    }
    if (ch == u(b'<') && next == Some(u(b'<'))) || (ch == u(b'(') && next == Some(u(b'('))) {
        return true;
    }
    if ch == u(b'$') && (next == Some(u(b'\'')) || next == Some(u(b'['))) && !powershell {
        return true;
    }
    if ch == u(b'$') && next == Some(u(b'{')) {
        return simple_param(text, at).is_none();
    }
    if !at_word_start(text, at) {
        return false;
    }
    let rest = js::slice(text, at, at + WORD_WINDOW);
    let word = |name: &str| {
        js::starts_with(rest, 0, name)
            && rest.get(name.len()).is_none_or(|&c| js::is_space_unit(c) || js::in_set(c, ";|&()"))
    };
    let powershell_form =
        js::starts_with(rest, 0, "@'") || js::starts_with(rest, 0, "@\"") || js::starts_with(rest, 0, "<#");
    word("case") || word("[[") || (powershell && powershell_form)
}

/// Past the `)` that closes a `(` already read, its body starting at `from`.
fn paren_end(text: &[u16], from: usize, powershell: bool, depth: usize) -> Option<usize> {
    if depth > MAX_DEPTH {
        return None;
    }
    let mut open = 1usize;
    let mut i = from;
    while i < text.len() {
        let ch = text[i];
        if ch == escape_of(powershell) {
            i += 2;
            continue;
        }
        if ch == u(b'\'') {
            i = js::find(text, b'\'', i + 1)? + 1;
            continue;
        }
        if ch == u(b'"') {
            i = double_quote_end(text, i + 1, powershell, depth)?;
            continue;
        }
        if unmodeled_at(text, i, powershell) {
            return None;
        }
        let end = nested_end(text, i, powershell, false, depth)?;
        if end > i {
            i = end;
            continue;
        }
        if ch == u(b'(') {
            open += 1;
        } else if ch == u(b')') {
            open -= 1;
            if open == 0 {
                return Some(i + 1);
            }
        }
        i += 1;
    }
    None
}

/// Where the `$(...)`, or backtick pair outside PowerShell, that starts at `at` ends.
pub fn substitution_end(text: &[u16], at: usize, powershell: bool) -> Option<usize> {
    if !js::is(text, at, b'`') && !(js::is(text, at, b'$') && js::is(text, at + 1, b'(')) {
        return None;
    }
    nested_end(text, at, powershell, false, 0).filter(|&end| end != at)
}

fn opens_substitution(source: &[u16], i: usize, powershell: bool) -> bool {
    (js::is(source, i, b'`') && !powershell) || (js::is(source, i, b'$') && js::is(source, i + 1, b'('))
}

/// The outer text, each substitution cut out, holds a quote left open or a parenthesis that does not balance.
fn outer_unreadable(outer: &[u16], powershell: bool) -> bool {
    let mut open = 0isize;
    let mut i = 0;
    while i < outer.len() {
        let ch = outer[i];
        if ch == escape_of(powershell) {
            i += 2;
            continue;
        }
        if ch == u(b'\'') {
            let Some(close) = js::find(outer, b'\'', i + 1) else { return true };
            i = close;
        } else if ch == u(b'"') {
            let Some(close) = double_quote_end(outer, i + 1, powershell, 0) else { return true };
            i = close - 1;
        } else if ch == u(b'(') {
            open += 1;
        } else if ch == u(b')') {
            open -= 1;
            if open < 0 {
                return true;
            }
        }
        i += 1;
    }
    open != 0
}

pub fn substitutions(text: &str, shell: &str) -> Substitutions {
    let source = js::units(text);
    let powershell = shell == "powershell";
    let mut found: Vec<Substitution> = Vec::new();
    let mut unreadable_at =
        if reads_typographic_quote(shell) { source.iter().position(|&c| is_typographic_quote(c)) } else { None };
    let mut quote = 0u16;
    let mut i = 0;
    while i < source.len() {
        let ch = source[i];
        let at = i;
        i += 1;
        if quote == u(b'\'') {
            if ch == u(b'\'') {
                quote = 0;
            }
            continue;
        }
        if ch == escape_of(powershell) {
            i += 1;
            continue;
        }
        if ch == u(b'\'') && quote == 0 {
            quote = u(b'\'');
            continue;
        }
        if ch == u(b'"') {
            quote = if quote == 0 { u(b'"') } else { 0 };
            continue;
        }
        let bad_param = quote == u(b'"')
            && ch == u(b'$')
            && js::is(&source, at + 1, b'{')
            && simple_param(&source, at).is_none();
        if bad_param || (quote == 0 && unmodeled_at(&source, at, powershell)) {
            unreadable_at.get_or_insert(at);
            continue;
        }
        let fed = quote == 0 && !powershell && js::in_set(ch, "<>") && js::is(&source, at + 1, b'(');
        if !fed && !opens_substitution(&source, at, powershell) {
            continue;
        }
        let end = if fed {
            // A process substitution is read as the `$(` it stands for.
            if js::is(&source, at + 2, b'(') { None } else { paren_end(&source, at + 2, powershell, 1) }
        } else {
            substitution_end(&source, at, powershell)
        };
        let Some(end) = end else {
            unreadable_at.get_or_insert(at);
            continue;
        };
        let width = if fed || ch == u(b'$') { 2 } else { 1 };
        found.push(Substitution {
            start: at,
            end,
            body: js::string(js::slice(&source, at + width, end - 1)),
            quoted: quote == u(b'"'),
        });
        i = end;
    }
    let mut outer = Vec::with_capacity(source.len());
    let mut from = 0;
    for s in &found {
        outer.extend_from_slice(js::slice(&source, from, s.start));
        outer.push(u(b'x'));
        from = s.end;
    }
    outer.extend_from_slice(js::slice(&source, from, source.len()));
    let unreadable = unreadable_at.is_some() || outer_unreadable(&outer, powershell);
    Substitutions { found, unreadable, unreadable_at }
}

pub fn substitution_bodies(text: &str, shell: &str) -> Vec<String> {
    substitutions(text, shell).found.into_iter().map(|s| s.body).collect()
}
