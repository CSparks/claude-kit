//! The one tokenizer the shell gates read command text with: where every quote, escape, operator and substitution ends.
//!
//! Every index is a UTF-16 unit index into the text, as in the JavaScript. `value` drops quotes and resolves escapes as
//! the shell does; `literal` keeps a bash backslash before a letter, digit, `.`, `_` or `-`.

mod scan;

use crate::js::{self, u};
use crate::shell_lexer_rules::{is_typographic_quote, reads_typographic_quote, rules_for, AMBIGUOUS};

pub use crate::shell_lexer_rules::reason;

#[derive(Clone, Copy, Debug, Default)]
pub struct LexOptions<'a> {
    /// `bash`, `powershell`, `cmd`, or empty for unknown.
    pub shell: &'a str,
    /// Quoting untrusted: quotes, backticks, brackets and angle brackets only separate words.
    pub blind: bool,
    /// A substitution's opener and closer separate words.
    pub flat: bool,
}

impl<'a> LexOptions<'a> {
    pub fn shell(shell: &'a str) -> Self {
        LexOptions { shell, ..Self::default() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Word,
    Op,
    Redirect,
    Heredoc,
    Open,
    Close,
    Comment,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    /// The operator of an `Op`, `Redirect`, `Heredoc`, `Open` or `Close` token; empty otherwise.
    pub op: &'static str,
    /// The text of a `Word` as written; `value` and `literal` are its readings. Empty for other kinds.
    pub raw: String,
    pub value: String,
    pub literal: String,
    /// A `Word` a redirection names.
    pub redirect: bool,
    pub start: usize,
    pub end: usize,
    /// Set on `Op`, `Open` and `Close` tokens only.
    pub depth: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub reason: &'static str,
    pub at: usize,
    /// Set on a case-statement mark only: whether the word stands where a command starts.
    pub command: Option<bool>,
}

impl Mark {
    /// True when it leaves the quoting of the line in doubt.
    pub fn is_doubt(&self) -> bool {
        AMBIGUOUS.contains(&self.reason) && (self.reason != reason::CASE_STATEMENT || self.command == Some(true))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ambiguity {
    pub reason: &'static str,
    pub at: usize,
    pub span: String,
}

#[derive(Clone, Debug, Default)]
pub struct Lexed {
    pub tokens: Vec<Token>,
    pub marks: Vec<Mark>,
    pub ambiguity: Option<Ambiguity>,
}

const SPAN_RADIUS: usize = 24;

fn describe(src: &[u16], reason: &'static str, at: usize) -> Ambiguity {
    let span = js::string(js::slice(src, at.saturating_sub(SPAN_RADIUS), at + SPAN_RADIUS));
    Ambiguity { reason, at, span: span.replace("\r\n", "\\n").replace('\n', "\\n") }
}

/// The first quote after a backslash or backtick.
fn legacy_escape(src: &[u16]) -> Option<usize> {
    src.windows(2).position(|w| (w[0] == u(b'\\') || w[0] == u(b'`')) && js::in_set(w[1], "\"'"))
}

/// The first backtick, caret, or backslash before a quote or operator.
fn unknown_escape(src: &[u16]) -> Option<usize> {
    (0..src.len()).find(|&i| {
        let c = src[i];
        c == u(b'`') || c == u(b'^') || (c == u(b'\\') && src.get(i + 1).is_some_and(|&n| js::in_set(n, "\"'();|&")))
    })
}

pub fn lex(text: &str, options: LexOptions) -> Lexed {
    let src = js::units(text);
    let rules = rules_for(options.shell, options.blind);
    let mut s = scan::State::new(&src, rules, options.blind, !options.blind && !options.flat);
    let mut i = 0;
    while i < src.len() {
        i = s.step(i);
    }
    s.close_open_constructs();
    let (mut tokens, mut marks) = (s.tokens, s.marks);
    if rules.legacy {
        if let Some(at) = legacy_escape(&src) {
            marks.push(Mark { reason: reason::ESCAPE, at, command: None });
        }
        if let Some(at) = unknown_escape(&src) {
            marks.push(Mark { reason: reason::UNKNOWN_ESCAPE, at, command: None });
        }
    }
    if !options.blind && reads_typographic_quote(options.shell) {
        if let Some(at) = src.iter().position(|&c| is_typographic_quote(c)) {
            marks.push(Mark { reason: reason::TYPOGRAPHIC, at, command: None });
        }
    }
    marks.sort_by_key(|m| m.at);
    tokens.sort_by_key(|t| t.start);
    let first = AMBIGUOUS.iter().find_map(|&wanted| marks.iter().find(|m| m.reason == wanted && m.is_doubt()));
    let ambiguity = first.map(|m| describe(&src, m.reason, m.at));
    Lexed { tokens, marks, ambiguity }
}

/// The word tokens of [`lex`].
pub fn words(text: &str, options: LexOptions) -> Vec<Token> {
    lex(text, options).tokens.into_iter().filter(|t| t.kind == TokenKind::Word).collect()
}
