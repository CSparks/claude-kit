//! The lexer's reading state and its steps: one call of [`State::step`] consumes the construct at an index.

mod groups;

use super::{reason, Mark, Token, TokenKind};
use crate::js::{self, u};
use crate::redirection_operator::belongs_to_redirection;
use crate::shell_lexer_rules::Rules;
use crate::shell_lexer_spans::{self as spans, Heredoc, LastLines, ReadAhead};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Quote {
    None,
    Single,
    Double,
    Ansi,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Inert {
    None,
    Line,
    Block,
    Body,
}

struct Word {
    start: usize,
    value: Vec<u16>,
    literal: Vec<u16>,
}

struct Opened {
    op: &'static str,
    at: usize,
    /// It or one around it is arithmetic.
    arithmetic: bool,
    /// It or one around it is a substitution.
    substituted: bool,
}

pub(super) struct State<'a> {
    src: &'a [u16],
    rules: &'static Rules,
    blind: bool,
    spans: bool,
    pub(super) tokens: Vec<Token>,
    pub(super) marks: Vec<Mark>,
    stack: Vec<Opened>,
    backtick: Option<usize>,
    quote: Quote,
    quote_at: usize,
    word: Option<Word>,
    target: bool,
    escaped_to: Option<usize>,
    /// The index after the closer of the last substitution: what stands there goes on with its word.
    glued_at: Option<usize>,
    inert: Inert,
    pending: Vec<Heredoc>,
    line_start: usize,
    ahead: ReadAhead,
    last_lines: LastLines<'a>,
}

const BASH_DOUBLE_ESCAPES: &str = "$`\"\\\n";

fn is_quote(unit: Option<u16>) -> bool {
    unit.is_some_and(|c| js::in_set(c, "\"'"))
}

impl<'a> State<'a> {
    pub(super) fn new(src: &'a [u16], rules: &'static Rules, blind: bool, spans: bool) -> Self {
        State {
            src, rules, blind, spans, tokens: Vec::new(), marks: Vec::new(), stack: Vec::new(), backtick: None,
            quote: Quote::None, quote_at: 0, word: None, target: false, escaped_to: None, glued_at: None,
            inert: Inert::None, pending: Vec::new(), line_start: 0, ahead: ReadAhead::default(),
            last_lines: LastLines::default(),
        }
    }

    fn depth(&self) -> usize {
        self.stack.len() + usize::from(self.backtick.is_some())
    }

    fn in_span(&self) -> bool {
        self.spans && (self.backtick.is_some() || self.stack.last().is_some_and(|open| open.substituted))
    }

    fn mark(&mut self, reason: &'static str, at: usize) {
        self.marks.push(Mark { reason, at, command: None });
    }

    fn emit(&mut self, kind: TokenKind, op: &'static str, start: usize, end: usize) {
        let depth = Some(self.depth());
        self.tokens.push(Token {
            kind, op, raw: String::new(), value: String::new(), literal: String::new(), redirect: false, start, end,
            depth,
        });
    }

    /// Appends text[from, to) to the current word: its raw units inside a substitution, else `value` (and `literal`).
    fn add_both(&mut self, from: usize, to: usize, value: &[u16], literal: &[u16]) {
        let raw = self.in_span().then(|| js::slice(self.src, from, to));
        let word = self.word.get_or_insert_with(|| Word { start: from, value: Vec::new(), literal: Vec::new() });
        word.value.extend_from_slice(raw.unwrap_or(value));
        word.literal.extend_from_slice(raw.unwrap_or(literal));
    }

    fn add(&mut self, from: usize, to: usize, value: &[u16]) {
        self.add_both(from, to, value, value);
    }

    /// Appends the units of the text itself.
    fn keep(&mut self, from: usize, to: usize) {
        let src = self.src;
        self.add(from, to, js::slice(src, from, to));
    }

    fn end_word(&mut self, at: usize) {
        let Some(word) = self.word.take() else { return };
        self.tokens.push(Token {
            kind: TokenKind::Word, op: "", raw: js::string(js::slice(self.src, word.start, at)),
            value: js::string(&word.value), literal: js::string(&word.literal), redirect: self.target,
            start: word.start, end: at, depth: None,
        });
        self.target = false;
    }

    fn close_quote(&mut self, i: usize, doubled: u8) -> usize {
        if self.rules.doubled && js::is(self.src, i + 1, doubled) {
            self.add(i, i + 2, &[u(doubled)]);
            self.quote_at = i + 1;
            return i + 2;
        }
        self.quote = Quote::None;
        self.add(i, i + 1, &[]);
        i + 1
    }

    fn quoted(&mut self, i: usize) -> usize {
        let (src, rules) = (self.src, self.rules);
        let ch = src[i];
        let next = src.get(i + 1).copied();
        match self.quote {
            Quote::Single if ch == u(b'\'') => return self.close_quote(i, b'\''),
            Quote::Single => {
                self.keep(i, i + 1);
                return i + 1;
            }
            Quote::Ansi => {
                if let (true, Some(next)) = (ch == u(b'\\'), next) {
                    self.add(i, i + 2, &[next]);
                    return i + 2;
                }
                if ch == u(b'\'') {
                    self.quote = Quote::None;
                    self.add(i, i + 1, &[]);
                } else {
                    self.keep(i, i + 1);
                }
                return i + 1;
            }
            Quote::Double | Quote::None => {}
        }
        if let (true, Some(next)) = (rules.in_double && rules.escape.map(u) == Some(ch), next) {
            let kept = if rules.ansi && !js::in_set(next, BASH_DOUBLE_ESCAPES) {
                vec![ch, next]
            } else if next == u(b'\n') {
                Vec::new()
            } else {
                vec![next]
            };
            self.flag_escaped(i);
            self.add(i, i + 2, &kept);
            return i + 2;
        }
        if ch == u(b'"') {
            return self.close_quote(i, b'"');
        }
        let substitution = ch == u(b'$') && next == Some(u(b'('));
        let tick = ch == u(b'`') && rules.backtick;
        if substitution || tick {
            self.mark(reason::QUOTED_SUBSTITUTION, i);
        }
        if substitution && rules.subs && self.ahead.holds_quote(src, i, rules.escape.unwrap_or(b'\\')) {
            self.mark(reason::QUOTE_IN_SUBSTITUTION, i);
        }
        if tick && spans::backtick_holds_quote(src, i) {
            self.mark(reason::QUOTE_IN_SUBSTITUTION, i);
        }
        self.keep(i, i + 1);
        i + 1
    }

    /// A PowerShell here-string is one quoted span to its closing line; a shell that may not read one marks it.
    fn here_string(&mut self, i: usize) -> Option<usize> {
        if self.rules.mark_here_strings {
            self.mark(reason::HERE_STRING, i);
            return None;
        }
        let Some(found) = spans::here_string(self.src, i) else {
            self.mark(reason::UNCLOSED, i);
            return None;
        };
        if js::is(self.src, i + 1, b'"') && found.body.windows(2).any(|w| w == [u(b'$'), u(b'(')]) {
            self.mark(reason::QUOTED_SUBSTITUTION, i);
        }
        self.add(i, found.end, &found.body);
        Some(found.end)
    }

    /// Comment text and heredoc bodies are inert: no quote, escape or substitution is read, operators still split.
    fn inert_step(&mut self, i: usize) -> usize {
        let (src, rules) = (self.src, self.rules);
        let ch = src[i];
        if self.inert == Inert::Block && js::starts_with(src, i, "#>") {
            self.inert = Inert::None;
            self.keep(i, i + 2);
            return i + 2;
        }
        let redirection = (ch == u(b'|') || ch == u(b'&')) && belongs_to_redirection(src, i);
        if ch == u(b'\n') || (js::in_set(ch, rules.ops) && !redirection) {
            return self.operator(i);
        }
        if js::is_space_unit(ch) && !self.in_span() {
            self.end_word(i);
            return i + 1;
        }
        self.keep(i, i + 1);
        i + 1
    }

    /// A newline ends a line comment, steps a heredoc body on to its terminator, and opens the bodies the line declared.
    fn newline(&mut self, i: usize) {
        let line = js::slice(self.src, self.line_start, i);
        self.line_start = i + 1;
        if self.inert == Inert::Line {
            self.inert = Inert::None;
        }
        if self.inert == Inert::Body && self.pending.first().is_some_and(|h| spans::terminates(line, h)) {
            self.pending.remove(0);
        }
        if self.inert == Inert::Body && self.pending.is_empty() {
            self.inert = Inert::None;
        }
        if self.inert != Inert::None || self.pending.is_empty() {
            return;
        }
        let (src, last_lines) = (self.src, &mut self.last_lines);
        self.pending.retain(|heredoc| last_lines.has_terminator(src, i + 1, heredoc));
        if !self.pending.is_empty() {
            self.inert = Inert::Body;
        }
    }

    /// An escaped escape character still reads as one to a program's own argument parser.
    fn flag_escaped(&mut self, i: usize) {
        let Some(&next) = self.src.get(i + 1) else { return };
        if js::in_set(next, self.rules.flags) && is_quote(self.src.get(i + 2).copied()) {
            self.mark(reason::ESCAPE, i + 1);
        }
        if self.rules.text_quote.map(u) == Some(next) {
            self.mark(reason::TEXT_QUOTE, i + 1);
        }
    }

    fn escaped(&mut self, i: usize, next: u16) -> usize {
        self.flag_escaped(i);
        self.escaped_to = Some(i + 2);
        if next == u(b'\n') && self.word.is_none() {
            return i + 2;
        }
        let value: &[u16] = if next == u(b'\n') { &[] } else { &[next] };
        let path_character = next < 128 && ((next as u8).is_ascii_alphanumeric() || js::in_set(next, "._-"));
        if self.rules.ansi && path_character {
            let literal = [self.src[i], next];
            self.add_both(i, i + 2, value, &literal);
        } else {
            self.add(i, i + 2, value);
        }
        i + 2
    }

    fn open_quote(&mut self, i: usize) -> usize {
        let ch = self.src[i];
        let dollar = js::at(self.src, i as isize - 1) == Some(u(b'$'));
        if dollar {
            self.mark(reason::DOLLAR, i - 1);
        }
        let ansi = self.rules.ansi && dollar && ch == u(b'\'') && self.escaped_to != Some(i);
        if ansi && !self.in_span() {
            if let Some(word) = self.word.as_mut() {
                word.value.pop();
                word.literal.pop();
            }
        }
        self.quote = match () {
            () if ansi => Quote::Ansi,
            () if ch == u(b'\'') => Quote::Single,
            () => Quote::Double,
        };
        self.quote_at = i;
        self.add(i, i + 1, &[]);
        i + 1
    }

    fn operator(&mut self, i: usize) -> usize {
        let src = self.src;
        let pair = [src[i], src.get(i + 1).copied().unwrap_or(0)];
        let double = match pair {
            [a, b] if a == u(b'|') && b == u(b'|') => Some("||"),
            [a, b] if a == u(b'&') && b == u(b'&') => Some("&&"),
            _ => None,
        };
        let length = if double.is_some() { 2 } else { 1 };
        if self.in_span() {
            self.keep(i, i + length);
        } else {
            self.end_word(i);
        }
        let op = double.unwrap_or(match src[i] {
            c if c == u(b'|') => "|",
            c if c == u(b'&') => "&",
            _ => ";",
        });
        self.emit(TokenKind::Op, op, i, i + length);
        if src[i] == u(b'\n') {
            self.newline(i);
        }
        i + length
    }

    pub(super) fn step(&mut self, i: usize) -> usize {
        let (src, rules) = (self.src, self.rules);
        let ch = src[i];
        let next = src.get(i + 1).copied();
        if self.inert != Inert::None {
            return self.inert_step(i);
        }
        if js::in_set(ch, rules.flags) && !matches!(self.quote, Quote::Single | Quote::Ansi) && is_quote(next) {
            self.mark(reason::ESCAPE, i);
        }
        if self.quote != Quote::None {
            return self.quoted(i);
        }
        if let (true, Some(next)) = (rules.escape.map(u) == Some(ch), next) {
            return self.escaped(i, next);
        }
        if rules.here_strings && ch == u(b'@') && spans::opens_here_string(src, i) {
            if let Some(end) = self.here_string(i) {
                return end;
            }
        }
        if js::in_set(ch, rules.quotes) {
            return self.open_quote(i);
        }
        if rules.text_quote.map(u) == Some(ch) {
            self.mark(reason::TEXT_QUOTE, i);
        }
        if !self.blind {
            self.mark_unbounded(i);
        }
        if rules.subs && ch == u(b'$') && next == Some(u(b'(')) {
            return self.open(i, "$(");
        }
        if rules.backtick && next == Some(u(b'(')) {
            if ch == u(b'<') {
                return self.open(i, "<(");
            }
            if ch == u(b'>') {
                return self.open(i, ">(");
            }
        }
        if ch == u(b'(') {
            return self.open(i, "(");
        }
        if ch == u(b')') {
            return self.close(i);
        }
        if ch == u(b'`') && rules.backtick {
            return self.backtick_span(i);
        }
        if (ch == u(b'|') || ch == u(b'&')) && belongs_to_redirection(src, i) {
            if !self.blind && ch == u(b'&') && next == Some(u(b'>')) && !self.in_span() {
                return self.redirect(i);
            }
            if self.in_span() {
                self.keep(i, i + 1);
            } else {
                self.end_word(i);
            }
            return i + 1;
        }
        if js::in_set(ch, rules.ops) {
            return self.operator(i);
        }
        if self.in_span() {
            self.keep(i, i + 1);
            return i + 1;
        }
        if js::is_space_unit(ch) || js::in_set(ch, rules.separators) {
            self.end_word(i);
            return i + 1;
        }
        if !self.blind && (ch == u(b'<') || ch == u(b'>')) {
            return self.redirect(i);
        }
        self.keep(i, i + 1);
        i + 1
    }

    /// Ends the last word and marks every quote or substitution still open.
    pub(super) fn close_open_constructs(&mut self) {
        self.end_word(self.src.len());
        if self.quote != Quote::None {
            self.mark(reason::UNCLOSED, self.quote_at);
        }
        let unclosed: Vec<usize> = self.stack.iter().filter(|o| o.op != "(").map(|o| o.at).collect();
        for at in unclosed.into_iter().chain(self.backtick) {
            self.mark(reason::UNCLOSED_SUBSTITUTION, at);
        }
    }
}
