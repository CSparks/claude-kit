//! Where the multi-line spans the lexer reads end: heredoc bodies, PowerShell here-strings, and the substitutions inside
//! a double-quoted string whose inner quotes a plain quote pairing would misread.

use std::collections::HashMap;

use crate::js::{at, find, in_set, is, slice, starts_with, u};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heredoc {
    pub word: Vec<u16>,
    pub dash: bool,
    pub end: usize,
    pub quoted: bool,
    pub escaped: bool,
}

/// The delimiter of the `<<` or `<<-` at `at_index`, quotes dropped; `end` is the index after the word.
pub fn heredoc_delimiter(text: &[u16], at_index: usize) -> Option<Heredoc> {
    let mut i = at_index + 2;
    let dash = is(text, i, b'-');
    if dash {
        i += 1;
    }
    while is(text, i, b' ') || is(text, i, b'\t') {
        i += 1;
    }
    let mut word = Vec::new();
    let mut quote = 0u16;
    let (mut quoted, mut escaped) = (false, false);
    while i < text.len() {
        let c = text[i];
        if quote != 0 {
            if c == quote {
                quote = 0;
            } else {
                word.push(c);
            }
        } else if c == u(b'"') || c == u(b'\'') {
            quote = c;
            quoted = true;
        } else if c == u(b'\\') {
            i += 1;
            word.extend(text.get(i).copied());
            quoted = true;
            escaped = true;
        } else if in_set(c, " \t\n;&|<>()") {
            break;
        } else {
            word.push(c);
        }
        i += 1;
    }
    (!word.is_empty() && quote == 0).then_some(Heredoc { word, dash, end: i, quoted, escaped })
}

/// True when the line ends that heredoc body (`<<-` strips leading tabs).
pub fn terminates(line: &[u16], heredoc: &Heredoc) -> bool {
    let tabs = if heredoc.dash { line.iter().take_while(|&&c| c == u(b'\t')).count() } else { 0 };
    line[tabs..] == heredoc.word[..]
}

/// Where each line of a text stands last, read once at the first question, so that a text of many heredocs is not searched
/// again for each.
#[derive(Default)]
pub struct LastLines<'a> {
    /// By the line as it stands, and by the line without its leading tabs.
    starts: Option<[HashMap<&'a [u16], usize>; 2]>,
}

impl<'a> LastLines<'a> {
    /// True when a line of `text` from `from` on, the start of one, ends the body.
    pub fn has_terminator(&mut self, text: &'a [u16], from: usize, heredoc: &Heredoc) -> bool {
        let starts = self.starts.get_or_insert_with(|| {
            let (mut whole, mut stripped) = (HashMap::new(), HashMap::new());
            let mut start = 0;
            for line in text.split(|&c| c == u(b'\n')) {
                whole.insert(line, start);
                stripped.insert(&line[line.iter().take_while(|&&c| c == u(b'\t')).count()..], start);
                start += line.len() + 1;
            }
            [whole, stripped]
        });
        starts[usize::from(heredoc.dash)].get(heredoc.word.as_slice()).is_some_and(|&last| last >= from)
    }
}

/// The length of the here-string opener (`@'` or `@"`, blanks and newline) at `at_index`, with its quote.
fn here_opener(text: &[u16], at_index: usize) -> Option<(usize, u16)> {
    if !is(text, at_index, b'@') {
        return None;
    }
    let quote = *text.get(at_index + 1)?;
    if quote != u(b'"') && quote != u(b'\'') {
        return None;
    }
    let mut i = at_index + 2;
    while is(text, i, b' ') || is(text, i, b'\t') {
        i += 1;
    }
    if is(text, i, b'\r') {
        i += 1;
    }
    is(text, i, b'\n').then_some((i + 1 - at_index, quote))
}

pub fn opens_here_string(text: &[u16], at_index: usize) -> bool {
    here_opener(text, at_index).is_some()
}

#[derive(Debug, PartialEq, Eq)]
pub struct HereString {
    pub end: usize,
    pub body: Vec<u16>,
}

/// The here-string opened at `at_index`; `None` when none opens there or it never closes.
pub fn here_string(text: &[u16], at_index: usize) -> Option<HereString> {
    let (opener, quote) = here_opener(text, at_index)?;
    let closer = [u(b'\n'), quote, u(b'@')];
    let from = at_index + opener - 1;
    let close = slice(text, from, text.len()).windows(closer.len()).position(|w| w == closer)? + from;
    Some(HereString { end: close + closer.len(), body: slice(text, at_index + opener, close).to_vec() })
}

/// The index of the newline ending the last body of `pending`, read from the line after `newline`; `None` when one never
/// ends.
fn skip_bodies(text: &[u16], newline: usize, pending: &[Heredoc]) -> Option<usize> {
    let mut k = newline + 1;
    for heredoc in pending {
        loop {
            if k > text.len() {
                return None;
            }
            let stop = find(text, b'\n', k).unwrap_or(text.len());
            let line = slice(text, k, stop);
            k = stop + 1;
            if terminates(line, heredoc) {
                break;
            }
        }
    }
    Some(k - 1)
}

/// The substitutions of one text that were read ahead to their end.
#[derive(Default)]
pub struct ReadAhead {
    passed: HashMap<usize, bool>,
}

impl ReadAhead {
    /// True when the `$(...)` at `at_index` of the text holds a quote or never closes. `escape` is the same at each call.
    pub fn holds_quote(&mut self, text: &[u16], at_index: usize, escape: u8) -> bool {
        match self.passed.get(&(at_index + 1)) {
            Some(known) => *known,
            None => holds_quote(text, at_index, escape, &mut self.passed),
        }
    }
}

/// True when the `$(...)` at `at_index` holds a double quote outside its heredoc bodies, comments and single quotes, or
/// never closes. Every bracket passed on the way is answered in `passed` too, by its index: a scan of its own would read
/// the same from there, unless a heredoc of the line around it is still to come.
fn holds_quote(text: &[u16], at_index: usize, escape: u8, passed: &mut HashMap<usize, bool>) -> bool {
    let mut open: Vec<Option<usize>> = Vec::new();
    let found = scan_group(text, at_index, escape, &mut open, passed);
    passed.extend(open.into_iter().flatten().map(|bracket| (bracket, true)));
    found
}

fn scan_group(text: &[u16], at_index: usize, escape: u8, open: &mut Vec<Option<usize>>, passed: &mut HashMap<usize, bool>) -> bool {
    let mut pending: Vec<Heredoc> = Vec::new();
    let mut j = at_index + 1;
    while j < text.len() {
        let c = text[j];
        if c == u(escape) {
            j += 2;
            continue;
        }
        if c == u(b'"') {
            return true;
        }
        if c == u(b'\'') {
            match find(text, b'\'', j + 1) {
                Some(close) => j = close + 1,
                None => return true,
            }
            continue;
        }
        let comment_lead = at(text, j as isize - 1).is_some_and(|p| in_set(p, " \t\n;&|("));
        if c == u(b'#') && comment_lead {
            match find(text, b'\n', j) {
                Some(end) => j = end,
                None => return true,
            }
            continue;
        }
        if starts_with(text, j, "<<") && !starts_with(text, j, "<<<") {
            pending.extend(heredoc_delimiter(text, j));
            j += 2;
            continue;
        }
        if c == u(b'\n') && !pending.is_empty() {
            match skip_bodies(text, j, &pending) {
                Some(end) => j = end + 1,
                None => return true,
            }
            pending.clear();
            continue;
        }
        if c == u(b'(') {
            open.push(pending.is_empty().then_some(j));
        }
        if c == u(b')') {
            passed.extend(open.pop().flatten().map(|bracket| (bracket, false)));
            if open.is_empty() {
                return false;
            }
        }
        j += 1;
    }
    true
}

/// True when the backtick span at `at_index` holds a double quote or never closes.
pub fn backtick_holds_quote(text: &[u16], at_index: usize) -> bool {
    let mut j = at_index + 1;
    while j < text.len() {
        if text[j] == u(b'\\') {
            j += 2;
            continue;
        }
        if text[j] == u(b'`') {
            return false;
        }
        if text[j] == u(b'"') {
            return true;
        }
        j += 1;
    }
    true
}
