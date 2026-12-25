//! Shell text whose quoted spans are prose for the write scan, never file operands. Prose is the quoted arguments of a
//! kit verb that starts a command at a real opener inside the segment, and the string literal of a segment that only
//! stores it in a variable. A double-quoted span holding a substitution is code and stays; a segment with an escaped
//! quote is returned unchanged.

use std::sync::LazyLock;

use regex::Regex;

use super::kit_led::{kit_led, KitCall};
use crate::js::{self, u, SPACE_CLASS};

const CONTROL: &str = "if|elseif|else|foreach|for|while|until|do|try|catch|finally|switch";

fn pattern(source: &str) -> Regex {
    Regex::new(&source.replace("{S}", SPACE_CLASS)).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static RUNS_TEXT: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\(|`|[<>]\("));
static ESCAPED_QUOTE: LazyLock<Regex> = LazyLock::new(|| pattern(r#"[\\`]["']"#));
static PS_LITERAL: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"^[{S}]*\$[A-Za-z0-9_:]+[{S}]*=[{S}]*@?(?:"[^"]*"|'[^']*')@?[{S}]*$"#));
static PS_HEAD: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^[{S}]*\$[A-Za-z0-9_:]+[{S}]*=[{S}]*(?:\$?\([{S}]*)?$"));
static BASH_LITERAL: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"^[A-Za-z_][A-Za-z0-9_]*=(?:"[^"]*"|'[^']*')[{S}]*$"#));
static BASH_HEAD: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_][A-Za-z0-9_]*=\$\([{S}]*$"));
static BLOCK_HEAD: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"^[{{S}}]*(?:{CONTROL})(?-u:\b)[^{{}}]*\{{[{{S}}]*$")));

/// The text runs a command: `$(`, a backtick, `<(` or `>(`.
pub fn runs_text(text: &str) -> bool {
    RUNS_TEXT.is_match(text)
}

#[derive(Clone, Copy)]
struct Quoted {
    start: usize,
    /// The index of the closing quote.
    end: usize,
    quote: u16,
}

/// The quoted spans; `None` when a quote never closes.
fn quote_spans(text: &[u16]) -> Option<Vec<Quoted>> {
    let mut spans = Vec::new();
    let mut open: Option<(usize, u16)> = None;
    for (i, &ch) in text.iter().enumerate() {
        match open {
            Some((start, quote)) if ch == quote => {
                spans.push(Quoted { start, end: i, quote });
                open = None;
            }
            None if ch == u(b'"') || ch == u(b'\'') => open = Some((i, ch)),
            _ => {}
        }
    }
    open.is_none().then_some(spans)
}

fn maskable(text: &[u16], span: Quoted) -> bool {
    let before = js::string(&text[..span.start]);
    let redirected = before.trim_end_matches(js::is_space).ends_with(['<', '>']);
    !redirected && !(span.quote == u(b'"') && runs_text(&js::string(&text[span.start..span.end])))
}

fn blank(text: &[u16], spans: &[Quoted], from: usize, to: usize) -> String {
    let mut out = text.to_vec();
    for &span in spans {
        if span.start < from || span.end >= to || !maskable(text, span) {
            continue;
        }
        for unit in &mut out[span.start + 1..span.end] {
            if *unit != u(b'\n') && *unit != u(b'\r') {
                *unit = u(b'x');
            }
        }
    }
    js::string(&out)
}

fn outside_quotes(text: &[u16], spans: &[Quoted], from: usize, to: usize) -> String {
    let mut out = Vec::new();
    let mut at = from;
    for span in spans.iter().filter(|s| s.start >= from && s.end < to) {
        out.extend_from_slice(js::slice(text, at, span.start));
        at = span.end + 1;
    }
    out.extend_from_slice(js::slice(text, at, to));
    js::string(&out)
}

/// The openers `[{(=]` followed, past any space, by something that is none of them: the opener's index and the start of
/// what follows.
fn openers(text: &[u16]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let opener = |c: u16| js::in_set(c, "{(=");
    text.iter().enumerate().filter_map(move |(i, &c)| {
        if !opener(c) {
            return None;
        }
        let start = i + 1 + text[i + 1..].iter().take_while(|&&c| js::is_space_unit(c)).count();
        text.get(start).filter(|&&next| !opener(next)).map(|_| (i, start))
    })
}

fn kit_call_range(
    text: &[u16],
    spans: &[Quoted],
    call: &KitCall,
    head: &Regex,
    write_word: &dyn Fn(&str) -> bool,
) -> Option<(usize, usize)> {
    let quoted = |at: usize| spans.iter().any(|s| at >= s.start && at <= s.end);
    for (opener, start) in openers(text) {
        let before = js::string(&text[..start]);
        if quoted(opener)
            || !(head.is_match(&before) || BLOCK_HEAD.is_match(&before))
            || !kit_led(&js::string(&text[start..]), call)
        {
            continue;
        }
        let mut end = start;
        while end < text.len() && !(js::in_set(text[end], "})({`") && !quoted(end)) {
            end += 1;
        }
        return (!write_word(&outside_quotes(text, spans, start, end))).then_some((start, end));
    }
    None
}

/// The segment with the content of its prose spans blanked, its length kept. `write_word` is true for text that names a
/// write tool.
pub fn mask_kit_prose(segment: &str, shell: &str, call: &KitCall, write_word: &dyn Fn(&str) -> bool) -> String {
    let text = js::units(segment);
    let spans = if ESCAPED_QUOTE.is_match(segment) { None } else { quote_spans(&text) };
    let Some(spans) = spans.filter(|s| !s.is_empty()) else { return segment.to_string() };
    let (literal, head): (&Regex, &Regex) =
        if shell == "powershell" { (&PS_LITERAL, &PS_HEAD) } else { (&BASH_LITERAL, &BASH_HEAD) };
    if literal.is_match(segment) {
        return blank(&text, &spans, 0, text.len() + 1);
    }
    match kit_call_range(&text, &spans, call, head, write_word) {
        Some((from, to)) => blank(&text, &spans, from, to),
        None => segment.to_string(),
    }
}
