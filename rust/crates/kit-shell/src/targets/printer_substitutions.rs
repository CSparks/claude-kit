//! The commands a printer's arguments run: the bodies of `$(...)`, `<(...)`, `>(...)` and backtick substitutions that
//! sit outside single quotes. echo and printf only print the rest of their arguments, so that text is no command.
//!
//! The line is read twice, with `$'...'` as a plain single-quoted string (PowerShell, `sh`) and as bash's escaped
//! string, and every body either reading finds is answered.

use super::quoting::Quotes;
use crate::backtick_span::backtick_span;
use crate::js::{self, u};
use crate::substitution_unread::unread_span;

/// Index of the `)` that closes the body starting at `from`, quotes and nested groups respected; the end when none.
fn close_paren(text: &[u16], from: usize, ansi_strings: bool) -> usize {
    let mut depth = 1;
    let mut quotes = Quotes::default();
    let mut i = from;
    while i < text.len() {
        let c = text[i];
        if quotes.open == 0 && c == u(b'(') {
            depth += 1;
        } else if quotes.open == 0 && c == u(b')') {
            depth -= 1;
            if depth == 0 {
                return if unread_span(&js::string(js::slice(text, from, i))) { text.len() } else { i };
            }
        }
        i += quotes.step(text, i, true, ansi_strings);
    }
    text.len()
}

fn heredoc_reading(text: &[u16], ansi_strings: bool) -> Vec<String> {
    let mut bodies = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        if c == u(b'\\') {
            i += 1;
        } else if c == u(b'`') {
            let (body, end) = backtick_span(text, i + 1);
            bodies.push(js::string(&body));
            i = end;
        } else if c == u(b'$') && text.get(i + 1) == Some(&u(b'(')) {
            let end = close_paren(text, i + 2, ansi_strings);
            bodies.push(js::string(js::slice(text, i + 2, end)));
            i = end;
        }
        i += 1;
    }
    bodies
}

fn line_reading(text: &[u16], ansi_strings: bool) -> Vec<String> {
    let mut bodies = Vec::new();
    let mut quotes = Quotes::default();
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        let double = quotes.open == u(b'"');
        let read = quotes.open != u(b'\'');
        if read && c == u(b'`') {
            let (body, end) = backtick_span(text, i + 1);
            bodies.push(js::string(&body));
            i = end + 1;
        } else if read && js::in_set(c, "$<>") && text.get(i + 1) == Some(&u(b'(')) && (c == u(b'$') || !double) {
            let end = close_paren(text, i + 2, ansi_strings);
            bodies.push(js::string(js::slice(text, i + 2, end)));
            i = end + 1;
        } else {
            i += quotes.step(text, i, true, ansi_strings);
        }
    }
    bodies
}

fn both_readings(text: &str, read: fn(&[u16], bool) -> Vec<String>) -> Vec<String> {
    let units = js::units(text);
    let mut bodies = read(&units, false);
    let more: Vec<String> = read(&units, true).into_iter().filter(|b| !bodies.contains(b)).collect();
    bodies.extend(more);
    bodies
}

/// The substitutions a heredoc body runs, outermost first: `$(...)` and backtick spans. Quotes outside a span mean
/// nothing; inside one the original text is kept, so a `)` in a quoted string does not end it.
pub fn heredoc_substitutions(text: &str) -> Vec<String> {
    both_readings(text, heredoc_reading)
}

/// One entry per outermost substitution, in text order; a nested one stays in its parent.
pub fn substitution_bodies(text: &str) -> Vec<String> {
    both_readings(text, line_reading)
}
