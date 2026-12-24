//! The commands a printer's arguments run: the bodies of `$(...)`, `<(...)`, `>(...)` and backtick substitutions that
//! sit outside single quotes. echo and printf only print the rest of their arguments, so that text is no command.
//!
//! The line is read twice, with `$'...'` as a plain single-quoted string (PowerShell, `sh`) and as bash's escaped
//! string, and every body either reading finds is answered.

use crate::backtick_span::backtick_span;
use crate::js::{self, u};
use crate::substitution_unread::unread_span;

/// Whether the `'` at `at` opens a `$'...'` string: an odd run of `$` stands before it, and no backslash escapes the run.
fn ansi_opens(text: &[u16], at: usize) -> bool {
    let dollars = text[..at].iter().rev().take_while(|&&c| c == u(b'$')).count();
    let slashes = text[..at - dollars].iter().rev().take_while(|&&c| c == u(b'\\')).count();
    // An escaped first `$` leaves the others to pair up.
    (dollars - (slashes % 2).min(dollars)) % 2 == 1
}

/// Index of the `)` that closes the body starting at `from`, quotes and nested groups respected; the end when none.
fn close_paren(text: &[u16], from: usize, ansi_strings: bool) -> usize {
    let mut depth = 1;
    let mut quote = 0;
    let mut ansi = false;
    let mut i = from;
    while i < text.len() {
        let c = text[i];
        if quote != 0 {
            if c == quote {
                quote = 0;
                ansi = false;
            } else if c == u(b'\\') && (quote == u(b'"') || ansi) {
                i += 1;
            }
        } else if c == u(b'\\') {
            i += 1;
        } else if c == u(b'"') || c == u(b'\'') {
            quote = c;
            ansi = ansi_strings && c == u(b'\'') && ansi_opens(text, i);
        } else if c == u(b'(') {
            depth += 1;
        } else if c == u(b')') {
            depth -= 1;
            if depth == 0 {
                return if unread_span(&js::string(js::slice(text, from, i))) { text.len() } else { i };
            }
        }
        i += 1;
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
    let mut single = false;
    let mut ansi = false;
    let mut double = false;
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        if single {
            if ansi && c == u(b'\\') {
                i += 1;
            } else {
                single = c != u(b'\'');
            }
        } else if c == u(b'\\') {
            i += 1;
        } else if c == u(b'\'') && !double {
            single = true;
            ansi = ansi_strings && ansi_opens(text, i);
        } else if c == u(b'"') {
            double = !double;
        } else if c == u(b'`') {
            let (body, end) = backtick_span(text, i + 1);
            bodies.push(js::string(&body));
            i = end;
        } else if js::in_set(c, "$<>") && text.get(i + 1) == Some(&u(b'(')) && (c == u(b'$') || !double) {
            let end = close_paren(text, i + 2, ansi_strings);
            bodies.push(js::string(js::slice(text, i + 2, end)));
            i = end;
        }
        i += 1;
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
