//! The quoted text of a bash line that feeds no interpreter, as UTF-16 ranges whose `<`, `|` and interpreter names are
//! text. Proven from the lexer's words: a line the lexer marks, and any PowerShell line, gives none. Three forms, each in
//! a segment whose output goes nowhere or only through reader programs: the quoted arguments of a kit verb; the program
//! of `python -c` / `node -e` that cannot reach a shell; the interpreter and script file of `node a.mjs` on a line where
//! nothing is fed.

use std::sync::LazyLock;

use regex::Regex;

use super::inert_code_body::proven_inert;
use super::kit_led::is_kit_tool;
use super::node_args::is_node_inline_flag;
use super::prose_segments::runs_text;
use super::shell_capable_code::is_shell_capable;
use crate::js::{self, u, SPACE_CLASS};
use crate::shell_lexer::{lex, reason, LexOptions, Mark, Token, TokenKind};

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

// Patterns with JavaScript's `i` flag are matched against ASCII-lowered text.
static INTERPRETER: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(?:node(?:js)?|python[0-9.]*|pypy[0-9.]*|py)(?:\.exe)?$"));
const READERS: &[&str] = &[
    "grep", "egrep", "fgrep", "rg", "ag", "ack", "cat", "less", "more", "head", "tail", "wc", "ls", "stat", "file",
    "diff", "cmp",
];
static PLAIN_ARGUMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z0-9_./=:+,%@~*?${}-]*$"));
static SCRIPT_FILE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\.(?:[cm]?js|pyw?)$"));
static NODE_FLAG: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^--(?:no-warnings|no-deprecation|trace-warnings|enable-source-maps|test)$"));
static PYTHON_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[BIuOEsSq]+$"));
static DURATION: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9]+(?:\.[0-9]+)?[smhd]?$"));
static INLINE_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:-c|-e|--eval|-p|--print)$"));
static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_][A-Za-z0-9_]*="));
static SINGLE_QUOTED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^'[^']*'$"));
static SINGLE_SPAN: LazyLock<Regex> = LazyLock::new(|| pattern(r"'[^']*'"));
static SPACES: LazyLock<Regex> = LazyLock::new(|| pattern(&format!("[{SPACE_CLASS}]+")));

/// A command word's name (path dropped) that is node or python.
pub fn is_interpreter(name: &str) -> bool {
    INTERPRETER.is_match(&name.to_ascii_lowercase())
}

/// A program that only reads its input and never runs it.
pub fn is_reader(name: &str) -> bool {
    READERS.contains(&name.to_ascii_lowercase().as_str())
}

fn is_node(name: &str) -> bool {
    name.get(..4).is_some_and(|head| head.eq_ignore_ascii_case("node"))
}

fn name_of(token: &Token) -> String {
    js::drop_path(&token.value).into_owned()
}

fn plain_word(token: &Token) -> bool {
    token.kind == TokenKind::Word && !token.redirect
}

fn runs_shell(token: &Token) -> bool {
    runs_text(&token.raw)
}

pub fn is_pipe(token: Option<&Token>) -> bool {
    token.is_some_and(|t| t.kind == TokenKind::Op && (t.op == "|" || t.op == "|&"))
}

fn reads_input_redirect(token: &Token) -> bool {
    token.kind == TokenKind::Redirect && token.op.contains('<')
}

fn feeds(token: &Token) -> bool {
    token.kind == TokenKind::Heredoc || reads_input_redirect(token)
}

/// The tokens between operators, each with the operator or group mark before and after it.
#[derive(Debug, Default)]
pub struct LineSegment<'a> {
    pub before: Option<&'a Token>,
    pub after: Option<&'a Token>,
    pub tokens: Vec<&'a Token>,
}

pub fn segments_of(tokens: &[Token]) -> Vec<LineSegment<'_>> {
    let mut out = Vec::new();
    let mut current = LineSegment::default();
    for token in tokens {
        if !matches!(token.kind, TokenKind::Op | TokenKind::Open | TokenKind::Close) {
            current.tokens.push(token);
            continue;
        }
        current.after = Some(token);
        out.push(current);
        current = LineSegment { before: Some(token), after: None, tokens: Vec::new() };
    }
    out.push(current);
    out
}

/// The segment's words from its command word on, env assignments before it dropped.
pub fn command_words<'a>(segment: &LineSegment<'a>) -> Vec<&'a Token> {
    let mut words: Vec<&Token> = segment.tokens.iter().copied().filter(|t| plain_word(t)).collect();
    match words.iter().position(|t| !ASSIGNMENT.is_match(&t.raw)) {
        Some(at) => words.split_off(at),
        None => Vec::new(),
    }
}

fn reads_only(lead: Option<&Token>) -> bool {
    lead.is_some_and(|lead| {
        let name = name_of(lead);
        !runs_shell(lead) && (is_reader(&name) || name.eq_ignore_ascii_case("cut"))
    })
}

fn leads_reader(segment: &LineSegment) -> bool {
    reads_only(command_words(segment).first().copied())
}

/// True when the segment's output goes nowhere or only through readers, to the end of its pipeline.
fn output_read(segments: &[LineSegment], index: usize) -> bool {
    let mut i = index;
    while is_pipe(segments[i].after) {
        if !segments.get(i + 1).is_some_and(leads_reader) {
            return false;
        }
        i += 1;
    }
    true
}

fn pipes_into_readers(segments: &[LineSegment]) -> bool {
    segments.iter().all(|segment| !is_pipe(segment.before) || leads_reader(segment))
}

/// Nothing in the line is fed: every pipe ends in a reader; no heredoc, `<` redirect, group or substitution stands in it.
fn feeds_nothing(tokens: &[Token], segments: &[LineSegment]) -> bool {
    let fed = |t: &Token| matches!(t.kind, TokenKind::Heredoc | TokenKind::Open | TokenKind::Close) || reads_input_redirect(t);
    !tokens.iter().any(fed) && pipes_into_readers(segments)
}

/// A bash line read exactly in which nothing is fed but readers. A subshell group may stand in it.
pub fn pipes_only_into_readers(text: &str, shell: &str) -> bool {
    if shell != "bash" || runs_text(text) {
        return false;
    }
    let lexed = lex(text, LexOptions::shell(shell));
    if !lexed.marks.is_empty() || lexed.tokens.iter().any(feeds) {
        return false;
    }
    pipes_into_readers(&segments_of(&lexed.tokens))
}

/// The interpreter word and the script file of a segment that runs one: after a loop's `do`, alone or behind
/// `timeout <duration>`, with only bare no-argument flags between them.
fn script_run<'a>(words: &[&'a Token]) -> Vec<&'a Token> {
    let looped = ["do", "then", "else"].iter().any(|w| words[0].value.eq_ignore_ascii_case(w));
    let body = &words[usize::from(looped)..];
    let timed = body.first().is_some_and(|t| name_of(t).eq_ignore_ascii_case("timeout"))
        && DURATION.is_match(body.get(1).map_or("", |t| t.value.as_str()));
    let Some((lead, rest)) = body.get(if timed { 2 } else { 0 }..).and_then(<[_]>::split_first) else {
        return Vec::new();
    };
    let name = name_of(lead);
    if words.iter().any(|t| runs_shell(t)) || !is_interpreter(&name) {
        return Vec::new();
    }
    let bare: &Regex = if is_node(&name) { &NODE_FLAG } else { &PYTHON_FLAG };
    let Some(script) = rest.iter().find(|t| !bare.is_match(&t.value)) else { return Vec::new() };
    let starts_plainly = script.value.chars().next().is_some_and(|c| !matches!(c, '$' | '`' | '-'));
    if !SCRIPT_FILE.is_match(&script.value.to_ascii_lowercase()) || !starts_plainly {
        return Vec::new();
    }
    vec![*lead, *script]
}

fn kit_prose<'a>(words: &[&'a Token]) -> Vec<&'a Token> {
    words[1..].iter().copied().filter(|t| t.raw.contains(['"', '\'']) && !runs_shell(t)).collect()
}

/// Bash expands nothing in a word that is one single-quoted span.
fn runs_as_shell(token: &Token, shell: &str) -> bool {
    runs_shell(token) && !(shell == "bash" && SINGLE_QUOTED.is_match(&token.raw))
}

fn inline_program<'a>(segment: &LineSegment<'a>, words: &[&'a Token], shell: &str) -> Vec<&'a Token> {
    let lead = words[0];
    let name = name_of(lead);
    let fed = is_pipe(segment.before) || segment.tokens.iter().any(|t| feeds(t));
    if fed || runs_shell(lead) || !is_interpreter(&name) {
        return Vec::new();
    }
    let node = is_node(&name);
    let flag = words
        .iter()
        .enumerate()
        .position(|(i, t)| i > 0 && (INLINE_FLAG.is_match(&t.value) || (node && is_node_inline_flag(&t.value))));
    let kind = if node { "node" } else { "python" };
    // Code is inert only when the exact grammar proves it, the flag's name before attached code aside.
    let runs = |code: &Token| {
        let program = match code.value.split_once('=') {
            Some((flag, attached)) if INLINE_FLAG.is_match(flag) || is_node_inline_flag(flag) => attached,
            _ => code.value.as_str(),
        };
        runs_as_shell(code, shell) || is_shell_capable(&code.value) || !proven_inert(program, kind)
    };
    if node && node_code_runs(words, &runs) {
        return Vec::new();
    }
    match flag.and_then(|at| words.get(at + 1)) {
        Some(code) if !runs(code) => vec![lead, *code],
        _ => Vec::new(),
    }
}

/// Node takes its program from `--eval=<code>` as from the next word, and the last of several wins: any of them that can
/// reach a shell keeps the whole segment judged.
fn node_code_runs(words: &[&Token], runs: &dyn Fn(&Token) -> bool) -> bool {
    words.iter().enumerate().skip(1).any(|(i, word)| {
        if !INLINE_FLAG.is_match(&word.value) && !is_node_inline_flag(&word.value) {
            return false;
        }
        if word.value.contains('=') { runs(word) } else { words.get(i + 1).is_some_and(|code| runs(code)) }
    })
}

/// The `$(` at `at` opens a plain reader command inside double quotes: a reader first, then words of name characters and
/// single-quoted text only, closed by its first `)`.
fn plain_reader(src: &[u16], at: usize) -> bool {
    if !js::is(src, at, b'$') || !js::is(src, at + 1, b'(') {
        return false;
    }
    let Some(close) = js::find(src, b')', at) else { return false };
    let body = js::slice(src, at + 2, close);
    if body.iter().any(|&c| c == u(b'\r') || c == u(b'\n')) || body.iter().filter(|&&c| c == u(b'\'')).count() % 2 == 1 {
        return false;
    }
    let body = js::string(body);
    let flat = SINGLE_SPAN.replace_all(&body, "q");
    let mut parts = SPACES.split(js::trim(&flat));
    let lead = parts.next().unwrap_or("");
    is_reader(lead) && parts.all(|word| PLAIN_ARGUMENT.is_match(word))
}

/// Every mark is a substitution inside double quotes whose body is a plain reader command.
pub fn readable_marks(src: &str, marks: &[Mark]) -> bool {
    let units = js::units(src);
    marks.iter().all(|m| m.reason == reason::QUOTED_SUBSTITUTION && plain_reader(&units, m.at))
}

type Pick = for<'a> fn(&LineSegment<'a>, &[&'a Token], &str, bool) -> Vec<&'a Token>;

fn line_spans(text: &str, shell: &str, pick: Pick) -> Vec<(usize, usize)> {
    if shell == "powershell" {
        return Vec::new();
    }
    let lexed = lex(text, LexOptions::shell(shell));
    if !readable_marks(text, &lexed.marks) {
        return Vec::new();
    }
    let segments = segments_of(&lexed.tokens);
    let unfed = feeds_nothing(&lexed.tokens, &segments);
    let mut out = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        let words = command_words(segment);
        if words.is_empty() || !output_read(&segments, index) {
            continue;
        }
        out.extend(pick(segment, &words, shell, unfed).iter().map(|t| (t.start, t.end)));
    }
    out
}

fn kit_led_words(words: &[&Token]) -> bool {
    is_kit_tool(&words[0].raw)
}

fn pick_inert<'a>(segment: &LineSegment<'a>, words: &[&'a Token], shell: &str, unfed: bool) -> Vec<&'a Token> {
    if kit_led_words(words) {
        return kit_prose(words);
    }
    let mut picked = inline_program(segment, words, shell);
    if unfed {
        picked.extend(script_run(words));
    }
    picked
}

fn pick_kit_prose<'a>(_: &LineSegment<'a>, words: &[&'a Token], _: &str, _: bool) -> Vec<&'a Token> {
    if kit_led_words(words) { kit_prose(words) } else { Vec::new() }
}

pub fn inert_spans(text: &str, shell: &str) -> Vec<(usize, usize)> {
    line_spans(text, shell, pick_inert)
}

/// Only the first form: the quoted arguments of a kit verb.
pub fn kit_prose_spans(text: &str, shell: &str) -> Vec<(usize, usize)> {
    line_spans(text, shell, pick_kit_prose)
}

/// The text with each range blanked, its length kept.
pub fn blank_spans(text: &str, spans: &[(usize, usize)]) -> String {
    let mut out = js::units(text);
    for &(from, to) in spans {
        let mut next = js::slice(&out, 0, from).to_vec();
        next.resize(next.len() + to.saturating_sub(from), u(b' '));
        next.extend_from_slice(js::slice(&out, to, out.len()));
        out = next;
    }
    js::string(&out)
}
