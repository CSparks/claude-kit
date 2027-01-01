//! Split of a shell line into segments at the operators the lexer finds, each tagged with the operator before it
//! (`start`, `|`, `||`, `&&`, `;`, `&`; a newline is `;`), and the readings of one segment's words.
//!
//! A line whose quoting the lexer cannot resolve is ambiguous: its segments cannot be trusted. A deny gate that sees it
//! tests the raw command, or judges the pieces of [`blind_segments`].

use std::sync::LazyLock;

use kit_base::msys_path::msys_to_native;
use kit_base::Env;
use regex::{Captures, Regex};

pub use crate::inert_heredoc::inert_text;
pub use crate::shell_lexer_rules::{is_typographic_quote, reads_typographic_quote};

use crate::js;
use crate::line_reader::{unnested_lines, Hides, Stop};
use crate::shell_lexer::{lex, reason, Ambiguity, LexOptions, Mark, Token, TokenKind};

pub const AMBIGUOUS_MESSAGE: &str =
    "Ambiguous shell quoting: rewrite the command without escaped quotes, or put the code in a scratchpad file.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub text: String,
    pub after: &'static str,
}

#[derive(Clone, Debug, Default)]
pub struct Segments {
    pub parts: Vec<Segment>,
    /// What made the quoting ambiguous; `None` when it is not.
    pub ambiguity: Option<Ambiguity>,
    /// The line with its quoted heredoc bodies cut, for gates that also test the raw command.
    pub text: String,
}

impl Segments {
    pub fn ambiguous(&self) -> bool {
        self.ambiguity.is_some()
    }

    fn same_as(&self, other: &Segments) -> bool {
        let plain = |read: &Segments| read.parts.iter().map(|part| (part.after, part.text.trim().to_string())).collect::<Vec<_>>();
        plain(self) == plain(other)
    }
}

/// The text between the operator tokens, each piece tagged with the operator before it.
fn pieces(text: &[u16], tokens: &[Token]) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut from = 0;
    let mut after = "start";
    for token in tokens.iter().filter(|t| t.kind == TokenKind::Op) {
        out.push(Segment { text: js::string(js::slice(text, from, token.start)), after });
        from = token.end;
        after = token.op;
    }
    out.push(Segment { text: js::string(js::slice(text, from, text.len())), after });
    out
}

/// The text with each comment that holds no quote character blanked to spaces, offsets kept.
fn without_comments(mut text: Vec<u16>, tokens: &[Token]) -> Vec<u16> {
    for token in tokens.iter().filter(|t| t.kind == TokenKind::Comment) {
        let end = token.end.min(text.len());
        let span = &mut text[token.start.min(end)..end];
        if !span.iter().any(|&c| js::in_set(c, "\"'")) {
            span.fill(js::u(b' '));
        }
    }
    text
}

pub fn segments(cmd: &str, shell: &str) -> Segments {
    let text = inert_text(cmd, shell);
    let lexed = lex(&text, LexOptions::shell(shell));
    let mut units = js::units(&text);
    if lexed.ambiguity.is_none() {
        units = without_comments(units, &lexed.tokens);
    }
    Segments { parts: pieces(&units, &lexed.tokens), ambiguity: lexed.ambiguity, text }
}

/// Where reading `text` stops being sure: at the first mark of doubt, or before it at a quoted substitution that opens a
/// heredoc, whose body may hold quotes of its own.
fn first_doubt(text: &[u16], marks: &[Mark]) -> usize {
    let opens_heredoc = |mark: &Mark| {
        let line = js::slice(text, mark.at, js::find(text, b'\n', mark.at).unwrap_or(text.len()));
        mark.reason == reason::QUOTED_SUBSTITUTION && line.windows(2).any(|pair| pair == [js::u(b'<'), js::u(b'<')])
    };
    marks.iter().find(|mark| mark.is_doubt() || opens_heredoc(mark)).map_or(0, |mark| mark.at)
}

/// What a shell runs of a command whatever it makes of the quoting. Each reading is judged on its own, and a command that
/// stands in any of them counts.
#[derive(Clone, Debug)]
pub struct Readings {
    pub all: Vec<Segments>,
    /// Why a part of it is in no reading, where one is.
    pub stopped: Result<(), Stop>,
}

impl Readings {
    pub fn parts(&self) -> impl Iterator<Item = &Segment> {
        self.all.iter().flat_map(|read| &read.parts)
    }
}

/// The readings of a command: the segments of the lexer, of an ambiguous line those above the doubt, and what
/// [`unnested_lines`] finds beside them. Bash runs each whole line before it reads the next, so a quote that never closes
/// stops none above it.
pub fn readings(cmd: &str, shell: &str) -> Readings {
    let read = segments(cmd, shell);
    let doubted = read.ambiguous();
    if shell != "bash" {
        let stopped = if doubted { Err(Stop::OtherShell) } else { Ok(()) };
        return Readings { all: vec![above_the_doubt(read, shell)], stopped };
    }
    let lines = unnested_lines(cmd);
    let mut stopped = lines.stopped;
    let mut all = vec![above_the_doubt(read, shell)];
    for text in std::iter::once(lines.text).chain(lines.without_texts) {
        let written = segments(&text, shell);
        if written.ambiguous() {
            stopped = Err(Stop::Quoting);
        }
        let written = above_the_doubt(written, shell);
        // The same segments in the same order run in the same folders.
        if all.iter().all(|known| !known.same_as(&written)) {
            all.push(written);
        }
    }
    if stopped.is_err_and(|stop| stop.hides() != Hides::Nothing) {
        // No operator is sure behind such a stop, so each piece between two of them may be a command.
        all.push(Segments { parts: blind_segments(cmd), ..Segments::default() });
    }
    Readings { all, stopped }
}

fn above_the_doubt(mut read: Segments, shell: &str) -> Segments {
    while read.ambiguous() {
        let units = js::units(&read.text);
        let doubt = first_doubt(&units, &lex(&read.text, LexOptions::shell(shell)).marks);
        let Some(end) = js::slice(&units, 0, doubt).iter().rposition(|&c| c == js::u(b'\n')) else { return Segments::default() };
        read = segments(&js::string(&units[..end]), shell);
    }
    read
}

/// The escape-rule name [`segments`] takes for a hook payload's tool.
pub fn shell_of_tool(tool_name: &str) -> &'static str {
    if tool_name.to_ascii_lowercase().contains("powershell") { "powershell" } else { "bash" }
}

/// Operator split that ignores quoting.
pub fn blind_segments(cmd: &str) -> Vec<Segment> {
    let lexed = lex(cmd, LexOptions { blind: true, ..LexOptions::default() });
    pieces(&js::units(cmd), &lexed.tokens)
}

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

// A double-quoted span holds backslash escapes as bash reads them; the escaped character may be a newline.
static ARG: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r#"(?:"(?:[^"\\]|\\(?s:.))*"|'[^']*'|[^{}"'])+"#, js::SPACE_CLASS)));
static WHOLLY_QUOTED: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^(?:"(?:[^"\\]|\\(?s:.))*"|'[^']*')$"#));
static DOUBLE_QUOTE_ESCAPE: LazyLock<Regex> = LazyLock::new(|| pattern("\\\\([\"\\\\$`])|\\\\\n"));
static QUOTED_SPAN: LazyLock<Regex> = LazyLock::new(|| pattern(r#""((?:[^"\\]|\\(?s:.))*)"|'([^']*)'"#));

const QUOTES: [char; 2] = ['"', '\''];

/// Whitespace-split tokens with every quoted span kept whole and its quotes in place.
pub fn shell_tokens(text: &str) -> Vec<String> {
    ARG.find_iter(text).map(|m| m.as_str().to_string()).collect()
}

/// True when the token is one quoted span.
pub fn is_wholly_quoted(token: &str) -> bool {
    WHOLLY_QUOTED.is_match(token)
}

/// One token without its quotes: only the outer pair when the token is one quoted span.
pub fn dequoted(token: &str) -> String {
    if !is_wholly_quoted(token) {
        return token.replace(QUOTES, "");
    }
    let inner = &token[1..token.len() - 1];
    if !token.starts_with('"') {
        return inner.to_string();
    }
    DOUBLE_QUOTE_ESCAPE.replace_all(inner, |c: &Captures| c.get(1).map_or("", |m| m.as_str()).to_string()).into_owned()
}

/// A token with each quoted span replaced by its content.
pub fn unquote_spans(token: &str) -> String {
    QUOTED_SPAN
        .replace_all(token, |c: &Captures| c.get(1).or_else(|| c.get(2)).map_or("", |m| m.as_str()).to_string())
        .into_owned()
}

/// Whitespace-split arguments with a quoted span kept whole and its quotes dropped.
pub fn shell_args(text: &str) -> Vec<String> {
    shell_tokens(text).iter().map(|t| t.replace(QUOTES, "")).filter(|t| !t.is_empty()).collect()
}

/// A shell path argument as a native path: one quote at either end stripped, MSYS `/d/x` and `/tmp/x` turned into their
/// Windows paths.
pub fn to_path(path: &str, env: &Env) -> String {
    let path = path.strip_prefix(QUOTES).unwrap_or(path);
    let path = path.strip_suffix(QUOTES).unwrap_or(path);
    msys_to_native(path, env.is_windows(), &env.temp_dir())
}

/// The directory a `cd [/d] <dir>` segment moves to, or empty when the segment is not a cd.
pub fn cd_target(segment: &str, env: &Env) -> String {
    let Some(rest) = segment.strip_prefix("cd") else { return String::new() };
    let target = rest.trim_start_matches(js::is_space);
    if target.len() == rest.len() || target.is_empty() {
        return String::new();
    }
    let after_drive_flag = target.strip_prefix("/d").and_then(|after| {
        let next = after.trim_start_matches(js::is_space);
        (next.len() < after.len() && !next.is_empty()).then_some(next)
    });
    to_path(js::trim(after_drive_flag.unwrap_or(target)), env)
}
