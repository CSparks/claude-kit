//! Finds the commands a gate cares about wherever a shell would run them: led past wrappers and grouping words, and
//! inside a command another command runs, to [`MAX_NESTING`] levels.

mod blocks;

use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::backtick_span::backtick_span;
use crate::command_lead::{command_name, escaped_name, lead_index, WalkOptions};
use crate::js::{self, u, SPACE_CLASS};
use crate::runner_texts::{reading, Reading, RunText};
use crate::continued_lines::join_continued;
use crate::shell_segments::{segments, shell_args, shell_tokens};
use crate::substitution_unread::unread_span;

pub use blocks::group_bodies;

pub const MAX_NESTING: usize = 4;

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static REDIRECT_TOKEN: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9]*[<>]{1,2}&?([^\n\r\u{2028}\u{2029}]*)$"));
static REDIRECTION_OR_QUOTED: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    pattern(&format!(r#"("[^"]*"|'[^']*')|[0-9]*[<>]{{1,2}}&?[{s}]*(?:"[^"]*"|'[^']*'|[^{s}|;&]+)"#))
});

/// The segment text without its redirections (`< f`, `<<'EOF'`, `> f`).
pub fn without_redirects(text: &str) -> String {
    REDIRECTION_OR_QUOTED
        .replace_all(text, |c: &Captures| c.get(1).map_or(" ", |m| m.as_str()).to_string())
        .into_owned()
}

/// A variable (`$S`, `${S}`) keeps its `$`: only a grouping `$(`, `(`, `{` or backtick and the closers after a word are
/// cut.
fn clean_word(word: &str) -> &str {
    if word.starts_with(['"', '\'']) {
        return word;
    }
    let mut word = word;
    while let Some(rest) = word.strip_prefix("$(").or_else(|| word.strip_prefix(['(', '{', '`'])) {
        word = rest;
    }
    let closers: &[char] = if word.contains("${") { &[')', '`'] } else { &[')', '}', '`'] };
    word.trim_end_matches(closers)
}

/// The words without grouping characters, empty ones dropped.
pub fn cleaned<S: AsRef<str>>(words: &[S]) -> Vec<String> {
    words.iter().map(|w| clean_word(w.as_ref())).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// The quote-aware tokens (quotes kept) without redirections; a `>` inside a quoted string stays.
pub fn command_tokens(text: &str) -> Vec<String> {
    let mut kept = Vec::new();
    let mut tokens = shell_tokens(text).into_iter();
    while let Some(token) = tokens.next() {
        match REDIRECT_TOKEN.captures(&token) {
            None => kept.push(token),
            Some(found) if found.get(1).is_none_or(|m| m.as_str().is_empty()) => {
                tokens.next();
            }
            Some(_) => {}
        }
    }
    kept
}

/// The command strings the lead command of a word list runs from its operands. The words are read cleaned of grouping
/// characters for their text, and as written for what an expansion hides.
fn runner_commands<'a>(written: &[String], shell: &'a str) -> Reading<'a> {
    let kept: Vec<&String> = written.iter().filter(|w| !cleaned(std::slice::from_ref(*w)).is_empty()).collect();
    let tokens = cleaned(written);
    let read = |name: &str, rest: &[String]| {
        let mut found = reading(name, rest, shell, false);
        found.unread |= reading(name, &kept[kept.len() - rest.len()..], shell, false).unread;
        found
    };
    let runs = |name: &str, rest: &[String]| {
        let found = read(name, rest);
        found.unread || !found.runs.is_empty()
    };
    let Some(at) = lead_index(&tokens, runs, &WalkOptions::default()) else { return Reading::default() };
    let rest = &tokens[at + 1..];
    let found = read(&command_name(&tokens[at]), rest);
    match escaped_name(&tokens[at]) {
        Some(name) if found.runs.is_empty() && !found.unread => read(&name, rest),
        _ => found,
    }
}

/// The index of the `)` closing the parenthesis opened before `from`, quotes respected; the end when it never closes.
fn closing_paren(text: &[u16], from: usize, escapes: bool) -> usize {
    let mut depth = 1;
    let mut quote = 0u16;
    let mut i = from;
    while i < text.len() {
        let c = text[i];
        if escapes && c == u(b'\\') && quote != u(b'\'') {
            i += 1;
        } else if quote != 0 {
            if c == quote {
                quote = 0;
            }
        } else if c == u(b'"') || c == u(b'\'') {
            quote = c;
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

/// The command text inside every `$(...)`, `<(...)`, `>(...)` and backtick pair a shell runs: none in a single-quoted
/// span or behind an escape. PowerShell has `$(...)` only. An unclosed one runs to the end.
pub fn substitutions(text: &str, shell: &str) -> Vec<String> {
    let text = js::units(text);
    let bash = shell != "powershell";
    let escape = if bash { u(b'\\') } else { u(b'`') };
    let mut found = Vec::new();
    let mut quote = 0u16;
    // A `$'...'` string reads its backslashes, so `\'` does not close it.
    let mut ansi = false;
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        let opens = text.get(i + 1) == Some(&u(b'('));
        if c == escape && (quote != u(b'\'') || ansi) {
            i += 1;
        } else if quote == u(b'\'') {
            if c == quote {
                quote = 0;
                ansi = false;
            }
        } else if quote != 0 && c == quote {
            quote = 0;
        } else if quote == 0 && (c == u(b'"') || c == u(b'\'')) {
            quote = c;
            ansi = bash && c == u(b'\'') && js::at(&text, i as isize - 1) == Some(u(b'$'));
        } else if opens && (c == u(b'$') || (bash && quote == 0 && (c == u(b'<') || c == u(b'>')))) {
            let end = closing_paren(&text, i + 2, bash);
            found.push(js::string(js::slice(&text, i + 2, end)));
            i = end;
        } else if bash && c == u(b'`') {
            let (body, end) = backtick_span(&text, i + 1);
            found.push(js::string(&body));
            i = end;
        }
        i += 1;
    }
    found
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NestedSegment<'a> {
    pub text: String,
    pub after: &'static str,
    pub shell: &'a str,
    /// What it runs was not all read: past the nesting limit, or a form not modelled. A caller refuses.
    pub cut: bool,
}

fn command_reading<'a>(text: &str, shell: &'a str) -> Reading<'a> {
    let joined = join_continued(text, shell);
    let mut found = runner_commands(&command_tokens(&joined.text), shell);
    found.unread |= joined.unread;
    found.runs.extend(substitutions(&joined.text, shell).into_iter().map(|text| RunText { text, shell }));
    found
}

/// The command texts one segment runs: its lead command's operand strings and every substitution, each with its shell.
pub fn command_runs<'a>(text: &str, shell: &'a str) -> Vec<RunText<'a>> {
    command_reading(text, shell).runs
}

fn nest<'a>(text: &str, shell: &'a str, depth: usize, out: &mut Vec<NestedSegment<'a>>) {
    for segment in segments(text, shell).parts {
        let found = command_reading(&segment.text, shell);
        let too_deep = depth >= MAX_NESTING;
        let cut = found.unread || (too_deep && !found.runs.is_empty());
        out.push(NestedSegment { text: segment.text, after: segment.after, shell, cut });
        for run in found.runs.into_iter().filter(|_| !too_deep) {
            nest(&run.text, run.shell, depth + 1, out);
        }
    }
}

/// Every segment of `text` and of every command text a segment runs, the nested ones after their parent.
pub fn nested_segments<'a>(text: &str, shell: &'a str) -> Vec<NestedSegment<'a>> {
    let mut out = Vec::new();
    nest(text, shell, 0, &mut out);
    out
}

/// What a found command is judged with.
#[derive(Clone, Copy, Debug)]
pub struct Call<'a> {
    /// The segment or part the command was read in.
    pub text: &'a str,
    /// The words before the command: wrappers, env assignments.
    pub lead: &'a [String],
    pub shell: &'a str,
}

/// The command a caller looks for, and what it says about one.
pub trait Lead {
    type Hit: PartialEq;
    fn is_lead(&self, name: &str, rest: &[String]) -> bool;
    /// The hits of the command found; `words` start at the command word.
    fn hits_of(&mut self, words: &[String], call: &Call) -> Vec<Self::Hit>;
    /// The hits of a segment not read whole: too much in its groups, commands nested past [`MAX_NESTING`], or an option
    /// not modelled. A caller that refuses on doubt answers one.
    fn too_many(&mut self, _call: &Call) -> Vec<Self::Hit> {
        Vec::new()
    }
}

/// The word index of the command in `text`, and its hits.
fn call_hits<L: Lead>(text: &str, shell: &str, lead: &mut L) -> (Option<usize>, Vec<L::Hit>) {
    let mut words = cleaned(&shell_args(&without_redirects(&join_continued(text, shell).text)));
    let at = lead_index(&words, |name, rest| lead.is_lead(name, rest), &WalkOptions::default());
    // A command found by its escaped reading is handed over by that name.
    if let Some(at) = at {
        if !lead.is_lead(&command_name(&words[at]), &words[at + 1..]) {
            if let Some(name) = escaped_name(&words[at]) {
                words[at] = name;
            }
        }
    }
    let hits = match at {
        Some(at) => lead.hits_of(&words[at..], &Call { text, lead: &words[..at], shell }),
        None => Vec::new(),
    };
    (at, hits)
}

/// Appends the hits without repeats: a command read both whole and in a part is one judgement.
fn add_distinct<H: PartialEq>(out: &mut Vec<H>, hits: Vec<H>) {
    for hit in hits {
        if !out.contains(&hit) {
            out.push(hit);
        }
    }
}

fn walk<L: Lead>(text: &str, shell: &str, lead: &mut L, depth: usize) -> Vec<L::Hit> {
    let mut own = Vec::new();
    let (at, hits) = call_hits(text, shell, lead);
    add_distinct(&mut own, hits);
    let inner = blocks::inner_parts(text, shell);
    let mut unled = Vec::new();
    if at.is_none() {
        unled.push(text);
    }
    for part in &inner.parts {
        let (at, hits) = call_hits(part, shell, lead);
        add_distinct(&mut own, hits);
        if at.is_none() {
            unled.push(part);
        }
    }
    let mut runs: Vec<RunText> = Vec::new();
    let mut unread = inner.cut;
    for part in unled {
        let joined = join_continued(part, shell);
        let found = runner_commands(&command_tokens(&joined.text), shell);
        unread |= found.unread || joined.unread;
        runs.extend(found.runs);
    }
    runs.extend(substitutions(text, shell).into_iter().map(|text| RunText { text, shell }));
    if unread || (depth >= MAX_NESTING && !runs.is_empty()) {
        let more = lead.too_many(&Call { text: "", lead: &[], shell });
        add_distinct(&mut own, more);
    }
    if depth >= MAX_NESTING {
        return own;
    }
    for run in runs {
        for segment in segments(&run.text, run.shell).parts {
            let hits = walk(&segment.text, run.shell, lead, depth + 1);
            add_distinct(&mut own, hits);
        }
    }
    own
}

/// The hits of one segment's lead command, of every such command in a parenthesised group or a block, and in a command
/// any of these runs from its operands or a substitution. A group or block only ever adds a judgement.
pub fn lead_command_hits<L: Lead>(text: &str, shell: &str, lead: &mut L) -> Vec<L::Hit> {
    walk(text, shell, lead, 0)
}
